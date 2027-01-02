// Workbench entry: Java LizzieFrame presentation state and incremental painters.
// Record and engine operations go through the Rust-owned command interface (app.ts).
import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import { getCurrentWindow } from "@tauri-apps/api/window";
import { apply, copyRecord, exportRecord, navigate, nextOnLine, run, saveRecord, saveRecordAs, state, subscribe, unavailable } from "./app";
import { pasteFromBoard } from "./tsumego/pictures";
import { bindSystemPaste, systemPasteKey, textTarget } from "./chrome/paste";
import { COMMANDS } from "./commands";
import { buildBottomBar, layoutBottomBar } from "./chrome/bottombar";
import { buildMenubar, menuOpen } from "./chrome/menubar";
import { bindCustomLayouts, secondaryMenuTitle } from "./chrome/menuModel";
import { installNativeMenu, menuModelReport, nativeMenuReport, refreshNativeMenu } from "./chrome/nativeMenu";
import { os } from "./design/theme";
import { mountWindowBar, setWindowTitle, titleReport } from "./chrome/windowBar";
import { buildToolbar, renderToolbar, topToolbarReport } from "./chrome/toolbar";
import { appVersion, onUnavailable, onView, snapshot } from "./contract/client";
import type { AnalysisStatus, ArrangeablePanel, BoardOverlayView, FloatSceneView, HistoryPoint, NodeAnalysisView, PanelArrangement, Point, SubBoardMode, WorkbenchView } from "./contract/generated";
import { dialogOpen, message } from "./dialogs";
import { errorText } from "./errorText";
import { format, product, setLanguage, t } from "./i18n";
import { guideReport, openGuide } from "./onboarding/guide";
import { boardGeom, CARD_INSET, cardLayout, mainMarginRatio, selectRange, SUB_MARGIN_RATIO, type BoardGeom, type DualPanels, type PanelId, type Panels, type Rect, type SidePanels } from "./workbench/layout";
import { type ArrangementFallback } from "./workbench/arrangement";
import { workbenchGeometry } from "./workbench/geometry";
import { bindEditLayout, dividerOwner, editArrangement, editing as layoutEditing, editReport, editUnavailable, handleEditLayoutKey, javaLayoutDividers, javaPreview, placeEdit } from "./workbench/editLayout";
import { applyLayout, handleLayoutKey } from "./workbench/extraMode";
import { bindPanels, controlsShowing, dividerDraft, dragHeld, handlePanelKey, layoutRequest, placeHandles } from "./workbench/panels";
import { definition, onPresentationChange, presentation } from "./workbench/presentation";
import { layoutSettingsReport } from "./workbench/layoutSettings";
import { saveAsReport } from "./workbench/layoutMenu";
import { independentReport, relayIndependent, startIndependent } from "./workbench/independent";
import type { IndependentInput } from "./workbench/independentModel";
import "./workbench/displayPage";
import "./about";
import "./update";
import "./dataMove";
import "./portableNotCopied";
import "./arrangementLeft";
import "./folderUnavailable";
import { startNoticesClosed } from "./startNotices";
import "./quickLinks";
import { boardUi, candidatesShownFor, onBoardUiChange } from "./display/state";
import { markTreeTooWide, onTreeTooWideCleared, treeFit } from "./display/variationTree";
import { onRegionUiChange, regionDrag } from "./analysis/region";
import { bindReplayHost, finishReplayBranch, replayLength, replaying, type ReplayTarget } from "./display/replay";
import { autoplayReport, autoReplayLength, bindAutoplayHost, subAutoplayLength, subWheeled } from "./display/autoplay";
import { bindClickReview, clickReviewReport, pointerAt, reviewScene } from "./display/clickReview";
import { moveRect, pointerOn, rectPointer } from "./display/moveRect";
import { forbiddenAt, forbiddenText, showBoardTip, type ShownTip } from "./display/forbidden";
import { paintingKey, paintingOpen, paintingReport } from "./display/painting";
import { sameAnalysis, sameHistory } from "./workbench/viewEquality";
import { consoleReport, startConsole } from "./engine/console";
import { downTitle, loadingDetailsReport, showLoadingDetails, startLoadingDetails, type LoadingDetails } from "./engine/loading";
import { handleEngineKey } from "./engine/keys";
import { rulesPanelReport } from "./engine/rules";
import { gomokuRecord, gomokuRulesReport } from "./editing/gomoku";
import { handleDisplayKey } from "./display/keys";
import { handleInfoKey } from "./analysis/infoCommands";
import { openAutoAnalysis } from "./quick/autoAnalysis";
import { bindScoreDialog, scoreDialogReport, scorePoint } from "./analysis/scoreDialog";
import { layerSignature, mainOwnership, searchSpeed, secondaryOwnership, startTitleUpdates, statScene, subOwnership, workbenchTitle } from "./analysis/info";
import { mountSetupBanner } from "./setup/banner";
import { benchmarkOutputReport } from "./setup/performance";
import { taskStopReport } from "./setup/dialog";
import "./editing/commands";
import "./analysis/graphCommands";
import { graphDestination, graphTarget, paintGraph, type GraphHits, type GraphReport } from "./analysis/graph";
import { matchPlaying, sideName } from "./match/state";
import { showMoveClock } from "./match/moveClock";
import { bindTables, boardPointerMoved, clearTableSelection, mainTableSignature, pageStep, redo, renderMainTable, resetTables, stepMainVariationOrMove, stepVariationOrMove, tableBranchLength, tablesReport, undo } from "./analysis/table";
import { frameReport, framesReport, handleTableKey, relayFrame, startFrame } from "./analysis/tableCommands";
import { handleHawkeyeKey, hawkeyeReport, relayHawkeye, startHawkeye } from "./hawkeye/commands";
import { commentaryReport, relayCommentary, renderCommentPanel, startCommentary } from "./commentary/commands";
import { batchReport, handleBatchKey, startBatchTable } from "./batch/commands";
import { controlPanelReport, startControlPanel } from "./control/commands";
import { bigWinrateReport, startBigWinrate } from "./bigWinrate/commands";
import { contributionReport } from "./contribution/window";
import { remoteComputeReport } from "./cloud/center";
import { engineListReport } from "./engine/catalog";
import { foxKifuReport, startFoxKifu } from "./foxkifu/commands";
import { startTencentKifu, tencentKifuReport } from "./tencentkifu/commands";
import { ogsKifuReport, startOgsKifu } from "./ogskifu/commands";
import { handleOnlineKey, onlineReport, startOnline } from "./online/commands";
import { bindCommentEditor, commentEditing } from "./editing/comment";
import { contextMenuItems, contextMenuOpen } from "./editing/contextMenu";
import { bindBoardInput, dragSelection, endSelection, handleEditKey, pressBoard, releaseBoard } from "./editing/input";
import { editing } from "./editing/state";
import { appMenuKey } from "./appMenuKey";
import { bindCaptureSurface, copyMainBoardPicture, copySubBoardPicture, saveMainBoardPicture, saveSubBoardPicture, saveWinratePicture } from "./recovery/capture";
import { startAutoSave } from "./recovery/commands";
import { clockText, handleGameKey } from "./game/commands";
import { handleMatchKey } from "./match/commands";
import { inspectMatchRules } from "./match/rulesDetails";
import { handleTsumegoKey } from "./tsumego/commands";
import { panelPreview } from "./tsumego/candidates";
import { bindTsumegoPanel, tsumegoPanelReport } from "./tsumego/panel";
import { calibrationReport } from "./tsumego/calibration/view";
import { frozenFrameMoves, proofFirst } from "./tsumego/model";
import { endPicking } from "./tsumego/verify";
import { handleReadBoardKey } from "./readboard/commands";
import { floatBoardReport, startFloatBoard } from "./readboard/floatBoard";
import { recoveryReport } from "./recovery/panel";
import { bindProblemPanel, problemsReport, renderProblemPanel } from "./quick/problems";
import { openAnalysisEngineSettings } from "./quick/analysisSettings";
import { flashWindowOpen, startFlash } from "./quick/flash";
import { openWholeGameAnalysis } from "./quick/wholeGame";
import { bindFunctionSearch, functionSearchReport } from "./search/controller";
import { strengthReport } from "./strength/dashboard";
import { appearanceRevision, onAppearanceChange, startAppearance } from "./appearance/state";
import { onStageChange, stageReady, stageRevision } from "./design/stage";
import "./appearance/commands";
import "./webBoard";
import { humanSlDisplay, humanSlGameActive, humanSlSession } from "./humansl/state";
import { coachInPopover, coachReport, placeCoach, type CoachSlot } from "./humansl/coach";
import { byoyomiSoundReport } from "./sound/byoyomiSounds";
import { stoneSoundReport } from "./sound/stoneSounds";
import {
  aiScoreText,
  loadImages,
  beginLiveStage,
  paintBackground,
  paintBoard,
  paintCaptured,
  paintStat,
  paintPlayStat,
  paintStatus,
  dualStripHeight,
  paintDualStrip,
  paintLiveStage,
  playouts,
  paintSubBoard,
  paintTree,
  paintTreeFit,
  prepare,
  coordinateLook,
  nameWinrates,
  rawNetLineShown,
  ARROW,
  SCROLLBAR,
  type BoardReport,
  type CapturedReport,
  type OwnershipLayer,
  type BoardScene,
  type FrostRegions,
  type LiveStage,
  type StageCards,
  type PreviewVariation,
  type StatReport,
  type StatusReport,
  type SubBoardReport,
  type SubBoardScene,
  type TreeMargin,
  type TreeRowNumber,
  type TreeViewport,
} from "./workbench/paint";

const $ = <T extends HTMLElement>(id: string) => document.getElementById(id) as T;
const PANEL_IDS: PanelId[] = ["captured", "stat", "graph", "comment", "status", "tree", "table", "sub"];
/** The panels holding X hides (Input.java:616-623): no divider beside them is placed meanwhile. */
const X_HIDES: Partial<Record<ArrangeablePanel, true>> = { VariationGraph: true, CandidateList: true, Comment: true };

let panels: Panels | null = null;
/** The panel arrangement the workbench was last laid out with, or why it shows the Java layout
 *  (null without an arrangement). */
let arrangement: { applied: PanelArrangement | null; fallback: ArrangementFallback | null } = { applied: null, fallback: null };
let stageCards: StageCards = { cards: [], dividers: [] };
let treeHits = new Map<string, number>();
let treeView: TreeViewport | null = null;
/** The tree panel shows the whole tree without scroll bars (shouldShowSimpleVariation). */
let treeFitShown = false;
/** The tree the panel last drew (state.nodes is replaced with every tree update). */
let treeSource = state.nodes;
let treeRevision = 0;
/** The row numbers the tree panel last drew and the margin it laid the lanes out with. */
let treeRowNumbers: TreeRowNumber[] = [];
let treeMargin: TreeMargin | null = null;
/** User scroll of the variation tree, for the position it was made at (`treeScrollFor`). */
let treeScroll: { top: number; left: number } | null = null;
let treeScrollFor = "";
/** A status-line notice replacing the shortcut hint for a few seconds. */
let notice: { text: string; until: number } | null = null;
let version = "";
/** The hovered candidate rank of the main (left) board, and of 双引擎模式's right board. */
let hoveredCandidate: number | null = null;
let hoveredCandidate2: number | null = null;
/** LizzieFrame.mouseOverCoordinate, shared by both boards: a point "x,y" or NEXT_MOVE. */
let hoveredPoint: string | null = null;
let subCandidate = 0;
let subLength: number | null = null;
/** The pointer rests on the sub board (SubBoardRenderer.isMouseOver with no-refresh-on-sub). */
let subOver = false;
/** The sub board's frozen analysis while the pointer rests there, for its position only. */
let subFrozen: { node: number; analysis: NodeAnalysisView | null; revision: number } | null = null;
let subFrozenRevision = 0;
type FrozenVariation = { key: string; pv: (Point | null)[]; pv_captures: Point[][]; pv_visits: number[] };
/** The hovered variation as first shown, kept while 鼠标悬停显示变化图时,变化图不刷新 is on. */
let hoverFrozen: FrozenVariation | null = null;
let hoverFrozen2: FrozenVariation | null = null;
let presentationFor = "";
/** The shown position's stones and side to play: a rotation, mirror or colour exchange keeps the
 *  node but changes them (Java rebuilds the board for SpinAndMirror). */
let positionStones = "";
let boardReport: BoardReport | null = null;
/** The 禁手点 tip the main board shows (text and client box), and what it was made from. */
let forbiddenTip: ShownTip | null = null;
let forbiddenTipKey = "null";
let subReport: SubBoardReport | null = null;
let statReport: StatReport | null = null;
let capturedReport: CapturedReport | null = null;
let statusReport: StatusReport | null = null;
/** 双引擎模式: the boards' rectangles, what the right board drew and the status strips as drawn. */
let dual: DualPanels | null = null;
let rightReport: BoardReport | null = null;
let dualStatus: string[] = [];
/** Where the main engine's strip of 双引擎模式 starts (its top, in the workbench). */
let dualStripTop = 0;
/** 思考模式 / 四方图模式's layout (the raw board or the four sub boards on the left). */
let side: SidePanels | null = null;
/** What 思考模式's raw board drew. */
let rawReport: BoardReport | null = null;
/** 四方图模式's sub boards (SubBoardRenderer setOrder 0-3): each one's candidate and wheel-stepped
 *  length; the pointer over any of them rests on all four (processSubOnMouseMoved). */
const quads = [0, 1, 2, 3].map((k) => ({ candidate: k, length: null as number | null, report: null as SubBoardReport | null }));
let quadOver = false;
let quadFrozen: { node: number; analysis: NodeAnalysisView | null; revision: number } | null = null;
/** 浮动小棋盘 (IndependentSubBoard): its candidate, branch length, pointer rest and frozen analysis. */
const floatSub = { candidate: 0, length: null as number | null, over: false, frozen: null as { node: number; analysis: NodeAnalysisView | null } | null };
/** Everything the boards draw from the view besides the position and analysis, per view. */
let displaySig = "";
let displaySig2 = "";
let displaySigFor: WorkbenchView | null = null;
/** What the win-rate graph last drew, and its hit-test sources (WinrateGraph's rendered points). */
let graphReport: GraphReport | null = null;
let graphHits: GraphHits | null = null;
/** WinrateGraph.mouseOverNode: the node under the pointer while 显示鼠标悬停信息 is on. */
let graphHover: number | null = null;
let historyByNode = new Map<number, HistoryPoint>();
/** Bumped when the shown analysis / history differ field-wise from the previous view's. */
let analysisRevision = 0;
let secondaryRevision = 0;
let historyRevision = 0;
let projectedAnalysis: NodeAnalysisView | null = null;
let projectedSecondary: NodeAnalysisView | null = null;
let projectedHistory: HistoryPoint[] = [];
let projectedView: WorkbenchView | null = null;

/** Java runtime caption keys (rule-set short names and rules summaries) must also be literal t()
 *  calls for bundle extraction. */
function rulesCaption(key: string | null): string | null {
  if (!key) return null;
  const captions: Record<string, string> = {
    "LizzieFrame.currentRules.chinese2027": t("LizzieFrame.currentRules.chinese2027"),
    "LizzieFrame.currentRules.chinese2027DrawToFirstPass": t("LizzieFrame.currentRules.chinese2027DrawToFirstPass"),
    "LizzieFrame.currentRules.chinese": t("LizzieFrame.currentRules.chinese"),
    "LizzieFrame.currentRules.chn-ancient": t("LizzieFrame.currentRules.chn-ancient"),
    "LizzieFrame.currentRules.japanese": t("LizzieFrame.currentRules.japanese"),
    "LizzieFrame.currentRules.tromp-taylor": t("LizzieFrame.currentRules.tromp-taylor"),
    "LizzieFrame.currentRules.goe": t("LizzieFrame.currentRules.goe"),
    "LizzieFrame.currentRules.others": t("LizzieFrame.currentRules.others"),
  };
  return captions[key] ?? t(key);
}

/** The captured panel's rules caption: the game's 本局规则 summary while there is one to inspect,
 *  else the foreground engine's rules (LizzieFrame.drawCaptured's moveOrRules). */
function capturedCaption(v: WorkbenchView): string | null {
  return v.match_rules_caption ?? rulesCaption(v.engine.rules_key);
}
/** The rules caption's text box as last drawn (panel coordinates), null when none is drawn. */
let captionBox: Rect | null = null;

/** The rank of the candidate at the hovered point in `analysis`, -1 for the 下一手 详细 point
 *  (BoardRenderer.mouseOveredMove). */
function hoveredOrder(analysis: NodeAnalysisView | null | undefined): number | null {
  if (hoveredPoint === null) return null;
  if (hoveredPoint === NEXT_MOVE) return -1;
  return analysis?.candidates.find((c) => c.point && `${c.point.x},${c.point.y}` === hoveredPoint)?.order ?? null;
}

/** Sets the hovered point; each board previews its own engine's candidate there (LizzieFrame.java:
 *  10120-10160, selectNormalVariation on both renderers). */
function hover(point: string | null) {
  if (hoveredPoint === point) return;
  hoveredPoint = point;
  hoveredCandidate = hoveredOrder(state.view?.analysis);
  hoveredCandidate2 = hoveredOrder(state.view?.secondary?.analysis);
  // notChangedMouseOverMove: a variation kept by 变化图不刷新 lasts only while the pointer stays.
  if (point === null) {
    hoverFrozen = null;
    hoverFrozen2 = null;
  }
  schedule();
}

/** The table or board explicitly selected the proof instead of an AI PV. */
const PROOF_MOVE = "proof";
/** `hoveredPoint` of the 下一手 详细 point. */
const NEXT_MOVE = "next";

/** BoardRenderer.mouseOveredMove for the intersection under the pointer (`at`, the whole square
 *  around it as BoardRenderer.convertScreenToCoordinates finds it; LizzieFrame.isMouseOver
 *  compares points). The 下一手 详细 point comes first; beyond 最大候选点数 the candidates exist
 *  only with show-nosugg-circle (BoardData.tryToLimitMoves), except a 优先分析此点 point of the
 *  foreground engine (BoardData.java:619-628). */
function hoverAt(v: WorkbenchView, at: Point | null) {
  if (!hoverAllowed(v) || !at) return hover(null);
  const near = (p: Point) => p.x === at.x && p.y === at.y;
  const doubleEngine = dual !== null;
  const next = nextMoveTarget(v) ?? (doubleEngine ? nextMoveTarget(v, v.secondary?.board ?? null) : null);
  if (next && near(next)) return hover(NEXT_MOVE);
  const limit = v.settings.engine.analysis.limitMaxSuggestion;
  const candidate = v.analysis?.candidates.find((c) => c.point && c.visits > 0 && near(c.point) &&
    (limit === 0 || c.order < limit || v.settings.display.noSuggCircle || c.kept ||
      v.engine.priority_points.some((p) => p.x === c.point!.x && p.y === c.point!.y)))
    ?? (doubleEngine ? v.secondary?.analysis?.candidates.find((c) => c.point && c.visits > 0 && near(c.point) &&
      (limit === 0 || c.order < limit || v.settings.display.noSuggCircle)) : undefined);
  const proof = proofFirst(v.tsumego);
  hover(candidate?.point ? `${candidate.point.x},${candidate.point.y}` : proof && near(proof) ? PROOF_MOVE : null);
}

/** Points ("x,y") of the candidates the core keeps beyond 最大候选点数 (MoveData.lastTimeUnlimited). */
function keptPoints(analysis: NodeAnalysisView | null): Set<string> {
  return new Set((analysis?.candidates ?? []).flatMap((c) => (c.kept && c.point ? [`${c.point.x},${c.point.y}`] : [])));
}

/** Cache line navigation only when the tree/position changes, not on engine frames. */
function projectAnalysis(v: WorkbenchView) {
  if (projectedView !== v) {
    projectedView = v;
    positionStones = `${v.position.to_play}:${v.position.stones.map((s) => (s === "Black" ? "b" : s === "White" ? "w" : ".")).join("")}`;
    if (!sameAnalysis(projectedAnalysis, v.analysis)) analysisRevision++;
    projectedAnalysis = v.analysis;
    const secondary = v.secondary?.analysis ?? null;
    if (!sameAnalysis(projectedSecondary, secondary)) secondaryRevision++;
    projectedSecondary = secondary;
    const historyChanged = !sameHistory(projectedHistory, v.history);
    projectedHistory = v.history;
    if (historyChanged) {
      historyRevision++;
      historyByNode = new Map(v.history.map((p) => [p.node, p]));
    }
  }
  const target = v.tsumego?.mode === "Frame" ? v.tsumego.target : null;
  const proof = proofFirst(v.tsumego);
  const lineKey = `${v.document.id}:${v.position.node}:${v.position.line_end}:${positionStones}:${target?.version ?? ""}:${target?.picking ?? ""}:${proof?.x ?? ""},${proof?.y ?? ""}`;
  if (presentationFor !== lineKey) {
    presentationFor = lineKey;
    hoveredCandidate = null;
    hoveredCandidate2 = null;
    hoveredPoint = null;
    hoverFrozen = null;
    hoverFrozen2 = null;
    resetTables();
    // SubBoardRenderer.clearAfterMove; the frozen sub board belongs to the position it was taken at.
    subCandidate = 0;
    subLength = null;
    subFrozen = null;
    quads.forEach((q, k) => {
      q.candidate = k;
      q.length = null;
    });
    quadFrozen = null;
    floatSub.candidate = 0;
    floatSub.length = null;
    floatSub.frozen = null;
  }
  // Reconcile all frozen candidates, including positions reachable by the wheel or
  // by the floating board clamping its cursor after the list shrinks.
  if (v.tsumego?.mode === "Frame") {
    if (subFrozen) subFrozen.analysis = frozenFrameMoves(subFrozen.analysis, v.analysis);
    if (quadFrozen) quadFrozen.analysis = frozenFrameMoves(quadFrozen.analysis, v.analysis);
    if (floatSub.frozen) floatSub.frozen.analysis = frozenFrameMoves(floatSub.frozen.analysis, v.analysis);
  }
  // Java keeps the hovered coordinate, even when streaming visits reorder the candidates.
  hoveredCandidate = hoveredOrder(v.analysis);
  hoveredCandidate2 = hoveredOrder(v.secondary?.analysis);
  subCandidate = Math.min(subCandidate, Math.max(0, subCandidateCount(v, subAnalysis(v)) - 1));
  if (displaySigFor !== v) {
    displaySigFor = v;
    const fg = v.engine.foreground;
    const limits = [v.settings.engine.analysis.limitMaxSuggestion, v.settings.engine.analysis.limitBranchLength];
    displaySig = JSON.stringify([v.settings.display, v.board, v.rawNet, fg?.katago ?? null, !!fg, ...limits]);
    const se = v.engine.secondary;
    displaySig2 = JSON.stringify([v.settings.display, v.secondary?.board ?? null, v.secondary?.rawNet ?? null, v.rawNet !== null, se?.katago ?? null, !!se, ...limits]);
  }
}

/** 棋盘下方显示黑白名字 whenever the record has a player name (BoardRenderer.isEmptyName), also for
 *  a new record whose names a game set. */
function namesUnderBoard(v: WorkbenchView): boolean {
  return v.settings.display.namesOnBoard && (v.document.info.black !== "" || v.document.info.white !== "");
}

/** BoardRenderer.isBigMargin: coordinates, names, the pure network line or a policy line below. */
function bigMargin(v: WorkbenchView): boolean {
  const fg = v.engine.foreground;
  return v.settings.display.coordinates || namesUnderBoard(v) || v.rawNet !== null || (boardUi.policy && !!fg && !fg.katago);
}

/** calculatePixelMargins' margin of the main board: isBigMargin's, widened for the theme's
 *  棋盘坐标 while coordinates show (CoordinateLabels.margin). */
function marginRatio(v: WorkbenchView): number {
  return mainMarginRatio(bigMargin(v), v.settings.display.coordinates ? coordinateLook(v.settings.theme).scale : 1);
}

/** Main-board geometry; painting and every hit test use this one margin (isBigMargin). */
function mainGeom(v: WorkbenchView, r: Rect): BoardGeom {
  return boardGeom(r, v.document.size.width, v.document.size.height, marginRatio(v));
}

/** LizzieFrame.isMouseOver: hovering previews candidates only while the side to move's candidates
 *  and 鼠标悬停显示变化图 are on; 纯网络 and 显示策略网络 (T) show no variation
 *  (BoardRenderer.java:1639-1644), so R has nothing to replay either. */
function hoverAllowed(v: WorkbenchView): boolean {
  return (v.whole_game.show_results || candidatesShownFor(v.position.to_play)) && (v.whole_game.show_results || v.settings.display.suggestionVariations) && v.rawNet === null && !boardUi.policy && !v.score;
}

/** The 下一手 详细 point while it shows (isShowingNextMoveBlunder): hovering it previews the actual
 *  move followed by the next position's best variation, before any candidate (1780-1799). Each
 *  board takes it from its own engine's overlay. */
function nextMoveTarget(v: WorkbenchView, overlay: BoardOverlayView | null = v.board): Point | null {
  return v.tsumego?.mode !== "Frame" && hoverAllowed(v) && v.settings.display.nextMoves && v.position.next_color ? overlay?.next_move?.point ?? null : null;
}

/** The hovered candidate's variation (BoardRenderer.prepareSelection, BoardRenderer.java:1640-1711)
 *  on the main board, or with `right` on 双引擎模式's right board from the secondary engine's
 *  results: frozen while 不刷新 is on, shortened by a running replay or auto-replay, and not shown
 *  for a candidate without enough playouts or beyond 最大候选点数 unless it is the next move or the
 *  variation auto-replays. */
function hoveredVariation(v: WorkbenchView, right = false): { target: ReplayTarget; preview: PreviewVariation | null } | null {
  if (v.tsumego?.mode === "Frame") {
    if (projectedView !== v) projectAnalysis(v);
    if (v.tsumego.target?.picking) return null;
  }
  // The suggestion pointed at in 死活分析's panel comes before the board's own hover.
  const listed = right ? null : panelPreview();
  if (!right && !listed && hoveredPoint === PROOF_MOVE) {
    const point = proofFirst(v.tsumego);
    if (!point || !hoverAllowed(v)) return null;
    const t = v.tsumego!.target!;
    const key = `${t.version}:proof:${t.proof!.task}:${point.x},${point.y}`;
    const length = replayLength(key) ?? tableBranchLength(key) ?? autoReplayLength(key, 1) ?? 1;
    return { target: { key, steps: 1 }, preview: { order: -2, pv: [point], pv_captures: [], pv_visits: [], length, proofSide: t.to_play } };
  }
  const analysis = right ? v.secondary?.analysis ?? null : v.analysis;
  const overlay = right ? v.secondary?.board ?? null : v.board;
  const hovered = right ? hoveredCandidate2 : hoveredCandidate;
  const candidates = analysis?.candidates ?? [];
  const nextPoint = hovered === -1 && !listed ? nextMoveTarget(v, overlay) : null;
  const c = listed ? candidates.find(({ point }) => point?.x === listed.point?.x && point?.y === listed.point?.y)
    : hoverAllowed(v) && !nextPoint ? candidates.find((c) => c.order === hovered) : undefined;
  // A row of the panel keeps its line while it is pointed at, and the board shows that one.
  const line = c && listed ? listed : c;
  if (line && v.tsumego?.mode === "Frame" && !line.pv.length) {
    if (right) hoverFrozen2 = null;
    else hoverFrozen = null;
    return null;
  }
  const point = nextPoint ?? c?.point;
  const info = overlay?.next_move;
  if (!point || (nextPoint && !info)) {
    if (right) hoverFrozen2 = null;
    else hoverFrozen = null;
    return null;
  }
  const source = nextPoint ? { pv: info!.pv, pv_captures: info!.pv_captures, pv_visits: info!.pv_visits } : { pv: line!.pv, pv_captures: line!.pv_captures, pv_visits: line!.pv_visits };
  const key = `${v.document.id}:${v.position.node}:${right ? "right:" : ""}${nextPoint ? "next" : ""}${point.x},${point.y}${v.tsumego?.mode === "Frame" ? `:${v.tsumego.target?.version ?? ""}` : ""}`;
  const before = right ? hoverFrozen2 : hoverFrozen;
  const frozen = listed || !v.settings.display.noRefreshOnMouse || before?.key !== key ? { key, ...source } : before;
  if (right) hoverFrozen2 = frozen;
  else hoverFrozen = frozen;
  const { pv, pv_captures, pv_visits } = frozen;
  const limit = v.settings.engine.analysis.limitBranchLength;
  const steps = limit > 0 ? Math.min(limit, pv.length) : pv.length;
  const target = { key, steps };
  const replayed = replayLength(key) ?? tableBranchLength(key) ?? autoReplayLength(key, steps);
  const order = nextPoint ? -1 : c!.order;
  if (c && !listed && replayed === null && !v.settings.display.autoReplayBranch) {
    // BoardRenderer.java:1669-1677: the actual next move and a 优先分析此点 point always preview.
    const next = v.position.next_moves[0];
    const priority = !right && v.engine.priority_points.some((p) => p.x === point.x && p.y === point.y);
    const needShow = (!!next && next.x === point.x && next.y === point.y) || priority;
    const ratio = c.allocation_visits / Math.max(1, ...candidates.map((x) => x.allocation_visits));
    const maxSuggestion = v.settings.engine.analysis.limitMaxSuggestion;
    // lastTimeUnlimited is kept for the main board's candidates only.
    const kept = !right && c.kept;
    if (!needShow && (ratio <= v.settings.display.minPlayoutRatio || (maxSuggestion > 0 && c.order + 1 > maxSuggestion && !kept)))
      return { target, preview: null };
  }
  return { target, preview: { order, pv, pv_captures, pv_visits, length: replayed ?? steps } };
}

function subAnalysis(v: WorkbenchView): NodeAnalysisView | null {
  return subFrozen && subFrozen.node === v.position.node ? subFrozen.analysis : v.analysis;
}

function subCandidateCount(v: WorkbenchView, analysis: NodeAnalysisView | null): number {
  return (analysis?.candidates.length ?? 0) + (proofFirst(v.tsumego) ? 1 : 0);
}

/** The proof is one separate choice before the engine's untouched candidate order. */
function subCandidateIndex(v: WorkbenchView, candidate: number): number {
  return candidate - (proofFirst(v.tsumego) ? 1 : 0);
}

/** A sub board's own cursor: its candidate index (bestmovesNum) and wheel-stepped length
 *  (displayedBranchLength; null is SHOW_NORMAL_BOARD, the whole variation). */
interface SubCursor {
  candidate: number;
  length: number | null;
}

/** processPressOnSub / processIndependentPressOnSub (LizzieFrame.java:10515-10586,
 *  IndependentSubBoard.java:361-373): a left press shows the next candidate, kept at the last one
 *  (getBestMove), a right press the previous one; the variation starts whole again. */
function pressSubCursor(v: WorkbenchView, cursor: SubCursor, analysis: NodeAnalysisView | null, button: number): void {
  const count = subCandidateCount(v, analysis);
  if (!count || (button !== 0 && button !== 2)) return;
  cursor.candidate = button === 0 ? Math.min(count - 1, cursor.candidate + 1) : Math.max(0, cursor.candidate - 1);
  cursor.length = null;
  schedule();
}

/** doBranchSub / IndependentSubBoard.doBranch (LizzieFrame.java:11994-12034,
 *  IndependentSubBoard.java:375-397): from the whole variation either direction shows its first
 *  move, then one move per notch within the (limit-branch-length) variation. */
function wheelSubCursor(v: WorkbenchView, cursor: SubCursor, analysis: NodeAnalysisView | null, mode: SubBoardMode, down: boolean): void {
  const candidates = analysis?.candidates ?? [];
  const c = candidates[Math.min(subCandidateIndex(v, cursor.candidate), candidates.length - 1)];
  if (!c || mode !== "Variation") return;
  const limit = v.settings.engine.analysis.limitBranchLength;
  const max = limit > 0 ? Math.min(limit, c.pv.length) : c.pv.length;
  if (max === 0) return;
  cursor.length = cursor.length === null ? 1 : Math.max(1, Math.min(max, cursor.length + (down ? 1 : -1)));
  schedule();
}

/** A sub board's scene (SubBoardRenderer) for `analysis` (the current node's or the frozen one);
 *  its ownership follows the shown variation's candidate (getEstimateArray). */
function subBoardScene(v: WorkbenchView, scene: BoardScene, analysis: NodeAnalysisView | null, candidate: number, length: number | null, over: boolean, mode: SubBoardMode, order: number): SubBoardScene {
  const proof = proofFirst(v.tsumego);
  const index = subCandidateIndex(v, candidate);
  const first = mode === "Variation" && index < 0 && proof ? { point: proof, side: v.tsumego!.target!.to_play } : null;
  const variation = mode === "Variation" && scene.candidatesShown && scene.engine ? analysis?.candidates : undefined;
  const needed = Math.max(0, subCandidateIndex(v, order)) + 1;
  const shown = variation && variation.length >= needed ? variation[Math.min(index, variation.length - 1)] : undefined;
  return {
    cols: scene.cols,
    rows: scene.rows,
    stones: v.position.stones,
    toPlay: scene.toPlay,
    mode,
    analysis,
    heat: v.analysis,
    candidate: index,
    proof: first,
    length,
    over,
    candidatesShown: scene.candidatesShown,
    engine: scene.engine,
    branchLimit: v.settings.engine.analysis.limitBranchLength,
    removeDead: v.settings.display.removeDeadInVariation,
    ownership: subOwnership(v, shown),
    order: needed - 1,
  };
}

function flash(text: string) {
  notice = { text, until: performance.now() + 4000 };
  schedule();
  setTimeout(schedule, 4050);
}

// ------------------------------------------------------------------ keyboard (Input.java:325-840)

if (os === "mac") bindSystemPaste(() =>
  dialogOpen() || flashWindowOpen() || menuOpen() || contextMenuOpen() || paintingOpen() || layoutEditing()
  || !!document.activeElement?.closest("#recovery") || !!document.getElementById("menubar")?.closest("[inert]"),
  pasteFromBoard,
);

/** Moves from the current node to the next (or previous) node with a comment, or to the line's
 *  end (root) without one (BoardHistoryNode.goToNextNodeWithComment / goToPreviousNodeWithComment). */
function commentDistance(forward: boolean): number {
  let node = state.view ? state.nodes.get(state.view.position.node) : undefined;
  let moves = 0;
  while (node) {
    const id = forward ? nextOnLine(node.id) : node.parent;
    const step = id === undefined || id === null ? undefined : state.nodes.get(id);
    if (!step) break;
    moves++;
    if (step.has_comment) break;
    node = step;
  }
  return moves;
}

/** Browsing keys of Input.keyPressed. Returns null for keys Java does not bind. Up / Down and
 *  PageUp / PageDown step a shown variation first; Ctrl+Up / Ctrl+Down and the comment keys are
 *  LizzieFrame.undo / redo (table.ts). */
function navigationFor(e: KeyboardEvent): (() => void) | null {
  const ctrl = e.ctrlKey || e.metaKey;
  switch (e.key) {
    case "ArrowUp":
      if (ctrl && e.shiftKey) return () => undo(commentDistance(false), { op: "PreviousComment" });
      if (e.shiftKey) return () => navigate({ op: "BranchStart" });
      return ctrl ? () => undo(10) : () => stepVariationOrMove(false);
    case "ArrowDown":
      if (ctrl && e.shiftKey) return () => redo(commentDistance(true), { op: "NextComment" });
      return ctrl ? () => redo(10) : () => stepVariationOrMove(true);
    case "ArrowLeft":
      return () => navigate(ctrl && !e.shiftKey ? { op: "BranchPoint" } : { op: "PreviousBranch" });
    case "ArrowRight":
      return () => navigate({ op: "NextBranch" });
    case "PageUp":
      return () => pageStep(false);
    case "PageDown":
      return () => pageStep(true);
    case "Home":
      return () => navigate({ op: "First" });
    case "End":
      return () => navigate({ op: "Last" });
    default:
      return null;
  }
}

/** Java key codes bound in Input.keyPressed besides navigation (letters, digits, punctuation). */
const JAVA_BOUND = new Set([..."ABCDEFGHIJKLMNOPQRSTUVWXYZ0123456789", " ", ",", ".", "[", "]", "Enter", "Delete", "Backspace"]);

document.addEventListener("keydown", (e) => {
  if (appMenuKey(e) || dialogOpen() || flashWindowOpen() || menuOpen() || contextMenuOpen() || textTarget(e.target)) return;
  if (systemPasteKey(e)) return;
  // 自由涂鸦 holds the keys while it is open; ESC closes it.
  if (paintingKey(e)) {
    e.preventDefault();
    return;
  }
  // The 存档与读档 controls keep their keys, like the Swing components holding the focus there.
  if (e.target instanceof Element && e.target.closest("#recovery")) return;
  // 布局编辑模式 takes its keys first: Alt+arrows on a grip move the panel and browse nothing.
  if (handleEditLayoutKey(e) || (e.key === "Escape" && endPicking()) || handleLayoutKey(e) || handlePanelKey(e) || handleReadBoardKey(e) || handleEngineKey(e) || handleEditKey(e) || handleMatchKey(e) || handleTsumegoKey(e) || handleGameKey(e) || handleDisplayKey(e) || handleInfoKey(e) || handleTableKey(e) || handleHawkeyeKey(e) || handleBatchKey(e) || handleOnlineKey(e)) {
    e.preventDefault();
    return;
  }
  const ctrl = e.ctrlKey || e.metaKey;
  const nav = navigationFor(e);
  if (nav) {
    e.preventDefault();
    nav();
    return;
  }
  // macOS turns Option+letter into another character; Java's VK code is the letter key itself.
  const key = e.altKey && /^Key[A-Z]$/.test(e.code) ? e.code.slice(3) : e.key.length === 1 ? e.key.toUpperCase() : e.key;
  if (key === "O" && !ctrl && !e.altKey && !e.shiftKey) {
    e.preventDefault();
    run({ type: "ChooseAndOpenRecord" });
  } else if (key === "A" && !ctrl && !e.altKey && !e.shiftKey) {
    e.preventDefault();
    void openAutoAnalysis();
  } else if (key === "A" && e.shiftKey && !ctrl && !e.altKey) {
    // Input.java:732-734: Shift+A is 清除Lizzie缓存(全局) (clearBoardStat).
    e.preventDefault();
    COMMANDS["menu.clearAllLizzieCache"].run();
  } else if (key === "V" && ctrl && !e.altKey) {
    e.preventDefault();
    if (!e.repeat) void pasteFromBoard();
  } else if (key === "S") {
    // Input.java VK_S, in Java's order of precedence.
    e.preventDefault();
    if (ctrl && e.shiftKey) void exportRecord("Raw");
    else if (ctrl && e.altKey) void exportRecord("Branch");
    else if (e.shiftKey && e.altKey) void saveWinratePicture();
    else if (e.shiftKey) void saveSubBoardPicture();
    else if (e.altKey) void saveMainBoardPicture();
    else if (ctrl) saveRecord();
    else saveRecordAs();
  } else if (key === "C" && (e.altKey || e.shiftKey || ctrl)) {
    // Input.java VK_C; plain C (coordinates) is a display key (display/keys.ts).
    e.preventDefault();
    if (e.altKey) void copySubBoardPicture();
    else if (e.shiftKey) void copyMainBoardPicture();
    else copyRecord();
  } else if (key === "B" && !ctrl && !e.altKey) {
    e.preventDefault();
    navigate({ op: "MainTrunk" });
  } else if (key === "B" && ctrl && e.shiftKey && !e.altKey) {
    e.preventDefault();
    void openWholeGameAnalysis();
  } else if (key === "B" && ctrl && !e.shiftKey && !e.altKey) {
    // Input.java VK_B: Ctrl+B 整盘速览（闪电）; Ctrl+Shift+B is 整盘深入分析.
    e.preventDefault();
    void startFlash({ kind: "WholeGame" });
  } else if (!e.metaKey && key !== " " && JAVA_BOUND.has(key)) {
    e.preventDefault();
    flash(product("unavailable"));
  }
});

// 搜索功能 (toolbar button, Ctrl+K / Cmd+K) is refused where workbench shortcuts are: in text controls
// (their own editing and the input method keep the key), menus, the context menu and progress windows.
// 自由涂鸦's layer holds the keys like Java's dialog, so the shortcut alone waits for it to close.
bindFunctionSearch((target) => textTarget(target) || dialogOpen() || flashWindowOpen() || menuOpen() || contextMenuOpen(), paintingOpen);
// 窗口 > 布局's custom layouts apply as the layout keys do.
bindCustomLayouts((id) => void applyLayout({ Custom: id }));

// ------------------------------------------------------------------ pointer

function bindPointer() {
  const main = $("main");
  // Input.mousePressed (Input.java:68-72): while scoring, a press on the drawn workbench (board,
  // sub board, graph, variation tree, panels) does nothing but a left click marks the board point.
  for (const type of ["mousedown", "mouseup", "click", "dblclick", "contextmenu"]) {
    main.addEventListener(type, (ev) => {
      const e = ev as MouseEvent;
      if (!state.view?.score) return;
      const board = (e.target as HTMLElement).closest("#board, #board2");
      if (board && state.view.tsumego?.target?.picking) return;
      if (!board && !(e.target as HTMLElement).closest("#sub, .quad, #graph, #tree, #captured, #stat")) return;
      e.preventDefault();
      e.stopPropagation();
      if (type !== "mousedown" || e.button !== 0 || !board) return;
      const point = boardPointAt(e.clientX, e.clientY);
      if (point) scorePoint(point);
    }, true);
  }
  // Input.mouseWheelMoved: per notch over the workbench, one step of the shown variation, else one
  // move. Scroll panes take their own wheel: the comment, the candidate list and the variation
  // tree while it is a JScrollPane (scrolled below); the whole-tree view has no scroll pane and
  // the workbench takes it.
  main.addEventListener(
    "wheel",
    (ev) => {
      if ((ev.target as HTMLElement).closest(`#comment, #table, ${treeFitShown ? "" : "#tree, "}#sub, .quad, #recovery`)) return;
      ev.preventDefault();
      if ((ev.target as HTMLElement).closest("#board, #board2") && state.view?.tsumego?.target?.picking) return;
      if (ev.deltaY !== 0) stepVariationOrMove(ev.deltaY > 0);
    },
    { passive: false },
  );
  // 双引擎模式: a press on the right board is a press on the same point of the main board
  // (BoardRenderer.convertScreenToCoordinates, BoardRenderer.java:4451).
  bindBoardInput([$("board"), $("board2")], {
    pointAt: boardPointAt,
    onNames: (clientX, clientY) => {
      const box = boardReport?.names?.box;
      if (!box || !panels) return false;
      const m = $("main").getBoundingClientRect();
      const x = clientX - m.left - panels.board.x;
      const y = clientY - m.top - panels.board.y;
      return x >= box.x && x < box.x + box.w && y >= box.y && y < box.y + box.h;
    },
    stoneAt: (p) => {
      const v = state.view;
      if (!panels || !v) return null;
      const geo = mainGeom(v, panels.board);
      const m = $("main").getBoundingClientRect();
      return { x: m.left + geo.x + geo.margin + p.x * geo.square, y: m.top + geo.y + geo.margin + p.y * geo.square, r: geo.stoneRadius };
    },
    previewMoves: () => {
      const v = state.view;
      const preview = v ? hoveredVariation(v)?.preview : null;
      // A proof is a single workbench move, not an engine variation to import.
      if (preview?.proofSide) return null;
      // The moves the board shows, passes included.
      const moves = preview?.pv.slice(0, preview.length);
      return moves?.length ? moves : null;
    },
    clearTableSelection,
    selectRange: (x1, y1, x2, y2) => {
      const v = state.view;
      if (!panels || !v) return null;
      const rect = $("main").getBoundingClientRect();
      const geo = mainGeom(v, dual && x1 - rect.left >= dual.right.x ? dual.right : panels.board);
      return selectRange(geo, x1 - rect.left, y1 - rect.top, x2 - rect.left, y2 - rect.top);
    },
  });
  // LizzieFrame.onMouseMoved (LizzieFrame.java:10120-10160): the point under the pointer on either
  // board is the hovered point of both. 思考模式's raw board takes no hover (the main renderer's
  // coordinates miss there).
  const pointerMoved = (ev: MouseEvent, right: boolean) => {
    const v = state.view;
    if (!v || !panels) return;
    if (v.tsumego?.target?.picking) {
      pointerAt(null);
      if (rectPointer("main", null)) schedule();
      hover(null);
      return;
    }
    const point = boardPointAt(ev.clientX, ev.clientY);
    // Input.mouseMoved only: a drag with a button held keeps the review (mouseDragged).
    if (ev.buttons === 0) pointerAt(point);
    // The right board's square is removed as soon as it is drawn (LizzieFrame.java:10147-10162).
    if (rectPointer("main", right ? null : point)) schedule();
    if (!boardPointerMoved(point !== null)) return;
    if (right && !dual) return hover(null);
    hoverAt(v, gridPoint(v, mainGeom(v, right && dual ? dual.right : panels.board), ev.clientX, ev.clientY));
  };
  $("board").addEventListener("mousemove", (ev) => pointerMoved(ev, false));
  $("board2").addEventListener("mousemove", (ev) => pointerMoved(ev, true));
  // The open board popup keeps the preview it was opened over.
  for (const id of ["board", "board2"]) {
    $(id).addEventListener("mouseleave", () => {
      finishReplayBranch();
      if (!contextMenuOpen()) hover(null);
      // onMouseExited: removeblock and clearPressStoneInfo(null).
      if (rectPointer("main", null)) schedule();
      pointerAt(null);
    });
  }
  // The replay ends when the window is no longer the active one (LizzieFrame.java:11650).
  window.addEventListener("blur", finishReplayBranch);
  // LizzieFrame.tryInspectMatchRulesAt (Input.java:93, 107; also during a match and with the
  // floating board): a left press on the rules caption's text opens 本局规则详情 while it shows
  // 本局规则; anywhere else, or on the engine's rules, it does nothing.
  const captured = $("captured");
  const captionPoint = (ev: MouseEvent) => {
    const r = captured.getBoundingClientRect();
    const [x, y, box] = [ev.clientX - r.left, ev.clientY - r.top, captionBox];
    return !!state.view?.match_rules_caption && !!box && x >= box.x && x <= box.x + box.w && y >= box.y && y <= box.y + box.h;
  };
  captured.addEventListener("mousedown", (ev) => {
    if (ev.button !== 0 || !captionPoint(ev)) return;
    ev.preventDefault();
    void inspectMatchRules();
  });
  captured.addEventListener("mousemove", (ev) => {
    captured.style.cursor = captionPoint(ev) ? "pointer" : "";
  });
  const sub = $("sub");
  sub.addEventListener("contextmenu", (ev) => ev.preventDefault());
  // LizzieFrame.java:10522-10532: left click the next candidate, right click the previous one; the
  // index stays at the last candidate (getBestMove) and the variation starts whole again.
  sub.addEventListener("mousedown", (ev) => {
    const v = state.view;
    const count = v ? subCandidateCount(v, subAnalysis(v)) : 0;
    if (!count || (ev.button !== 0 && ev.button !== 2)) return;
    ev.preventDefault();
    subCandidate = ev.button === 0 ? Math.min(count - 1, subCandidate + 1) : Math.max(0, subCandidate - 1);
    subLength = null;
    schedule();
  });
  // LizzieFrame.java:10688-10703: forward from the whole variation starts at its first move.
  sub.addEventListener("wheel", (ev) => {
    ev.preventDefault();
    const v = state.view, c = v ? subAnalysis(v)?.candidates[subCandidateIndex(v, subCandidate)] : undefined;
    if (!v || !c || ev.deltaY === 0 || v.settings.display.subBoard !== "Variation") return;
    const limit = v.settings.engine.analysis.limitBranchLength;
    const max = limit > 0 ? Math.min(limit, c.pv.length) : c.pv.length;
    // A running sub-board autoplay hands its length to the wheel (SubBoardRenderer.wheeled).
    const current = subLength ?? subAutoplayLength();
    if (current === null) {
      if (ev.deltaY > 0 && max > 0) subLength = 1;
    } else if (ev.deltaY > 0) subLength = Math.min(max, current + 1);
    else subLength = Math.max(1, current - 1);
    subWheeled();
    schedule();
  }, { passive: false });
  // processSubOnMouseMoved / onMouseExited (LizzieFrame.java:9872-9930, 10042-10068): with
  // no-refresh-on-sub the resting pointer freezes the sub board; leaving resets it.
  sub.addEventListener("mousemove", () => {
    if (subOver) return;
    subOver = true;
    schedule();
  });
  sub.addEventListener("mouseleave", () => {
    const frozen = subOver && !!state.view?.settings.display.noRefreshOnSub;
    subOver = false;
    subFrozen = null;
    if (frozen) {
      subCandidate = 0;
      subLength = null;
    }
    schedule();
  });
  // 四方图模式 (LizzieFrame.java:9872-9884, 9904-9923, 10515-10586, 10628-10681): each sub board
  // steps its own candidate and branch; the pointer resting on any of them rests on all four.
  quads.forEach((q, k) => {
    const el = $(`quad${k}`);
    el.addEventListener("contextmenu", (ev) => ev.preventDefault());
    el.addEventListener("mousedown", (ev) => {
      const v = state.view;
      if (!v) return;
      ev.preventDefault();
      pressSubCursor(v, q, quadAnalysis(v), ev.button);
    });
    el.addEventListener("wheel", (ev) => {
      ev.preventDefault();
      const v = state.view;
      if (v && ev.deltaY !== 0) wheelSubCursor(v, q, quadAnalysis(v), quadMode(v, k), ev.deltaY > 0);
    }, { passive: false });
    el.addEventListener("mousemove", () => {
      if (quadOver) return;
      quadOver = true;
      schedule();
    });
    el.addEventListener("mouseleave", (ev) => {
      if ((ev.relatedTarget as Element | null)?.classList.contains("quad")) return;
      const frozen = quadOver && !!state.view?.settings.display.noRefreshOnSub;
      quadOver = false;
      quadFrozen = null;
      // clearAfterMove: each board back at its own candidate and whole variation.
      if (frozen) quads.forEach((other, j) => Object.assign(other, { candidate: j, length: null }));
      schedule();
    });
  });
  const graph = $("graph");
  /** The graph target a click (or the latest drag event) asks for; Swing's invokeLater coalescing. */
  let queuedGraph: { node: number; document: number; withinBranch: boolean } | null = null;
  let navigatingGraph = false;
  const graphNodeAt = (e: MouseEvent): number | null => {
    const r = graph.getBoundingClientRect();
    return graphHits ? graphTarget(graphHits, Math.floor(e.clientX - r.left), Math.floor(e.clientY - r.top)) : null;
  };
  /** LizzieFrame.onClicked / onMouseDragged: the latest target wins and a drag miss clears it;
   *  each one is reached from the position current when it runs (goToWinrateGraphTarget). */
  const goToGraphNode = async (target: number | null, withinBranch: boolean) => {
    const v = state.view;
    queuedGraph = target === null || !v ? null : { node: target, document: v.document.id, withinBranch };
    if (!queuedGraph || navigatingGraph) return;
    navigatingGraph = true;
    try {
      while (queuedGraph) {
        const q = queuedGraph;
        queuedGraph = null;
        const now = state.view;
        // LizzieFrame.java:10374-10377: no graph navigation while an AI 陪练 session exists.
        if (!now || now.document.id !== q.document || now.human_sl) continue;
        const node = graphDestination(state.nodes, now.position.node, now.position.line_end, q.node, q.withinBranch);
        if (node !== null) await run({ type: "GotoNode", node });
      }
    } finally { navigatingGraph = false; }
  };
  const setGraphHover = (node: number | null) => {
    if (graphHover === node) return;
    graphHover = node;
    schedule();
  };
  graph.addEventListener("contextmenu", (ev) => ev.preventDefault());
  graph.addEventListener("mousedown", (ev) => {
    if (!state.view) return;
    // An AI 陪练 session ignores presses on the graph (LizzieFrame.java:10374-10377; a right press
    // is onClickedRight, which returns during the session).
    if (state.view.human_sl) {
      ev.preventDefault();
      return;
    }
    if (ev.button === 2) {
      // Off the board: openRightClickMenu clears the table selection, else undoForRightClick.
      ev.preventDefault();
      if (!clearTableSelection()) undo(1);
      return;
    }
    if (ev.button !== 0) return;
    ev.preventDefault();
    const target = graphNodeAt(ev);
    if (target !== null) void goToGraphNode(target, false);
    const drag = (e: MouseEvent) => void goToGraphNode(graphNodeAt(e), true);
    const end = () => { document.removeEventListener("mousemove", drag); document.removeEventListener("mouseup", end); };
    document.addEventListener("mousemove", drag);
    document.addEventListener("mouseup", end);
  });
  // processMouseMoveOnWinrateGraph: hovering redraws the graph only; a drag keeps the hovered node.
  graph.addEventListener("mousemove", (ev) => {
    if (ev.buttons === 0 && state.view?.settings.display.mouseOverWinrateGraph) setGraphHover(graphNodeAt(ev));
  });
  graph.addEventListener("mouseleave", () => setGraphHover(null));
  const tree = $("tree");
  // BasicScrollPaneUI: the vertical bar if shown, else the horizontal one; unit increment 16 x 3
  // rows per notch (LizzieFrame.java:806-807).
  tree.addEventListener(
    "wheel",
    (ev) => {
      if (treeFitShown) return;
      ev.preventDefault();
      const step = Math.sign(ev.deltaY || ev.deltaX) * TREE_UNIT * 3;
      if (treeView?.vertical && !ev.shiftKey) scrollTree(step, 0);
      else if (treeView?.horizontal) scrollTree(0, step);
    },
    { passive: false },
  );
  tree.addEventListener("mousedown", (ev) => {
    if (ev.button !== 0 || !treeView || !panels) return;
    const r = tree.getBoundingClientRect();
    const x = ev.clientX - r.left;
    const y = ev.clientY - r.top;
    const v = treeView;
    if (v.vertical && x >= panels.tree.w - SCROLLBAR && y < v.viewH) {
      pressScrollbar(ev, "vertical", y);
      return;
    }
    if (v.horizontal && y >= panels.tree.h - SCROLLBAR && x < v.viewW) {
      pressScrollbar(ev, "horizontal", x);
      return;
    }
    for (const [k, id] of treeHits) {
      const [hx, hy] = k.split(",").map(Number);
      if (Math.abs(hx - x) <= 8 && Math.abs(hy - y) <= 8) {
        run({ type: "GotoNode", node: id });
        return;
      }
    }
  });
}

/** JScrollBar unit increment of the variation tree. */
const TREE_UNIT = 16;

/** Scrolls the variation tree viewport; the scroll holds until the browsing position changes,
 *  when renderVarTree centres the current node again. */
function scrollTree(dTop: number, dLeft: number) {
  if (!treeView) return;
  const from = treeScroll ?? { top: treeView.top, left: treeView.left };
  treeScroll = {
    top: Math.max(0, Math.min(from.top + dTop, treeView.maxY - treeView.viewH)),
    left: Math.max(0, Math.min(from.left + dLeft, treeView.maxX - treeView.viewW)),
  };
  schedule();
}

/** Arrow buttons scroll one unit, the track one visible extent toward the press, and the thumb
 *  drags (BasicScrollBarUI). */
function pressScrollbar(ev: MouseEvent, axis: "vertical" | "horizontal", at: number) {
  const v = treeView!;
  const vertical = axis === "vertical";
  const bar = (vertical ? v.vertical : v.horizontal)!;
  const length = vertical ? v.viewH : v.viewW;
  const content = vertical ? v.maxY : v.maxX;
  const move = (d: number) => (vertical ? scrollTree(d, 0) : scrollTree(0, d));
  ev.preventDefault();
  if (at < ARROW) return move(-TREE_UNIT);
  if (at >= length - ARROW) return move(TREE_UNIT);
  const along = at - ARROW;
  if (along < bar.thumbStart) return move(-length);
  if (along >= bar.thumbStart + bar.thumb) return move(length);
  const startPointer = vertical ? ev.clientY : ev.clientX;
  const startOffset = vertical ? v.top : v.left;
  const ratio = (content - length) / Math.max(1, bar.track - bar.thumb);
  const drag = (e: MouseEvent) => {
    const target = startOffset + ((vertical ? e.clientY : e.clientX) - startPointer) * ratio;
    const current = treeScroll ?? { top: v.top, left: v.left };
    if (vertical) scrollTree(target - current.top, 0);
    else scrollTree(0, target - current.left);
  };
  window.addEventListener("mousemove", drag);
  window.addEventListener("mouseup", () => window.removeEventListener("mousemove", drag), { once: true });
}

/** The intersection under a client point: on the main board, or in 双引擎模式 on whichever board
 *  is there (both show the same position). */
function boardPointAt(clientX: number, clientY: number): Point | null {
  const v = state.view;
  if (!panels || !v) return null;
  const rect = $("main").getBoundingClientRect();
  // 思考模式: the raw board first, then the main board (LizzieFrame.java:9611-9614).
  const second = dual ? dual.right : definition(v).format === "Thinking" && side ? side.aux : null;
  const onSecond = second && clientX - rect.left >= second.x && clientX - rect.left < second.x + second.w && clientY - rect.top < second.y + second.h;
  return gridPoint(v, mainGeom(v, second && (dual ? clientX - rect.left >= dual.right.x : onSecond) ? second : panels.board), clientX, clientY);
}

/** BoardRenderer.convertScreenToCoordinates: the intersection of board `geo` whose square holds a
 *  client point, null off the board. */
function gridPoint(v: WorkbenchView, geo: BoardGeom, clientX: number, clientY: number): Point | null {
  const { width, height } = v.document.size;
  const rect = $("main").getBoundingClientRect();
  const x = clientX - rect.left - geo.x - geo.margin;
  const y = clientY - rect.top - geo.y - geo.margin;
  const cx = Math.floor((x + geo.square / 2) / geo.square);
  const cy = Math.floor((y + geo.square / 2) / geo.square);
  return cx >= 0 && cy >= 0 && cx < width && cy < height ? { x: cx, y: cy } : null;
}

// ------------------------------------------------------------------ rendering

let pending = false;
function schedule() {
  if (pending) return;
  pending = true;
  requestAnimationFrame(() => {
    pending = false;
    render();
  });
}

function place(el: HTMLElement, r: Rect) {
  el.style.left = `${r.x}px`;
  el.style.top = `${r.y}px`;
  el.style.width = `${r.w}px`;
  el.style.height = `${r.h}px`;
}

/** Per-panel input signatures: a panel repaints only when what it shows changed. */
const lastSig: Record<string, string> = {};
function changed(panel: string, sig: string): boolean {
  if (lastSig[panel] === sig) return false;
  lastSig[panel] = sig;
  return true;
}

/** The wallpaper with its cards is a static background of #main, one per size and layout: its
 *  object URL and what it was painted for (`sig` the render's background signature, `look` its
 *  appearance part), when (`at`, the liquid highlight's moment) and the regions it frosted. `image`
 *  keeps the decoded picture alive while it is shown. */
let backgroundUrl: string | null = null;
let installed: { sig: string; look: string; at: number; frost: FrostRegions; image: HTMLImageElement } | null = null;
/** The stages whose background is being painted, encoded or decoded, and the last one whose
 *  picture could not be made (not tried again until another stage is shown). */
const encoding = new Set<string>();
let failed: string | null = null;
async function installBackground(sig: string, look: string, w: number, h: number, stage: StageCards) {
  encoding.add(sig);
  const at = Date.now();
  const frost: FrostRegions = [];
  const blob = await paintBackground(w, h, stage, at, frost);
  // A background swapped in before its picture is decoded is drawn as nothing for a frame or more
  // (the wallpaper and every card vanish): it replaces the shown one only once decoded.
  const url = blob && URL.createObjectURL(blob);
  const image = new Image();
  if (url) image.src = url;
  const decoded = url !== null && (await image.decode().then(() => true, () => false));
  encoding.delete(sig);
  if (!decoded || current?.sig !== sig) {
    if (url) URL.revokeObjectURL(url);
    if (!decoded && current?.sig === sig) failed = sig;
    return;
  }
  if (backgroundUrl) URL.revokeObjectURL(backgroundUrl);
  backgroundUrl = url;
  const main = $("main");
  main.style.backgroundImage = `url(${url})`;
  main.style.backgroundSize = `${w}px ${h}px`;
  const first = !installed;
  installed = { sig, look, at, frost, image };
  handOffLiveStage();
  if (first) whenIdle(warmLiveStage, 2000);
}

/** Encoding the stage takes from a tenth of a second to over a second, and a background swapped
 *  in shows a frame late; until the static background shows the stage of the last render, that
 *  stage is painted instead, in the same render as the panels, into this canvas under them (a
 *  separator drag held or a window resized changes it every frame, a panel shown or hidden, a mode
 *  or a zoom once). It goes two frames after a background swapped in for that stage, so that it
 *  has been drawn, and at once when the stage comes back to the background shown all along. It
 *  shows over the stage colour of #main as the static background does (not over that background,
 *  which a wallpaper not opaque everywhere would let through). */
const stageLive = document.createElement("canvas");
stageLive.id = "stageLive";
stageLive.style.display = "none";
stageLive.style.pointerEvents = "none";
stageLive.style.backgroundColor = "inherit";
let liveStage: { look: string; stage: LiveStage } | null = null;
/** A background swapped in has not been drawn yet: the live stage stays until it has. */
let handOff = 0;

/** The stage of the last render: its background signature, appearance part, size and cards. */
let current: { sig: string; look: string; w: number; h: number; stage: StageCards } | null = null;
/** A resized window changes the stage every frame and each encode would be superseded before it
 *  lands: none starts until the workbench has kept its size this long (ms). */
const RESIZE_SETTLE = 150;
let sizedAt = 0;
let settleTimer = 0;
let encodeAsked = false;

/** Shows the stage of this render: the live stage covers while the background shown is another
 *  one (or one swapped in is not drawn yet), and the static background follows the stage once it
 *  rests. Before the first background there is nothing to cover. */
function showStage(sig: string, look: string, w: number, h: number, stage: StageCards) {
  if (current && (current.w !== w || current.h !== h)) sizedAt = performance.now();
  current = { sig, look, w, h, stage };
  if (sig !== failed) failed = null;
  if (installed && (installed.sig !== sig || handOff)) paintStageLive(sig, look, w, h, stage);
  else hideLiveStage();
  askEncode();
}

/** Whether the background of the last render's stage is still to be made and that stage rests (no
 *  separator drag held, the size kept for RESIZE_SETTLE; a render follows once it has). */
function encodeDue(): boolean {
  if (!current || current.sig === installed?.sig || current.sig === failed || encoding.has(current.sig) || dragHeld()) return false;
  const wait = RESIZE_SETTLE - (performance.now() - sizedAt);
  if (wait <= 0) return true;
  window.clearTimeout(settleTimer);
  settleTimer = window.setTimeout(schedule, wait + 1);
  return false;
}

/** Encodes the stage of the last render once it rests, after the frame this render paints: that
 *  frame shows the stage live, and the encode would take it again. */
function askEncode() {
  if (encodeAsked || !encodeDue()) return;
  encodeAsked = true;
  whenIdle(() => {
    encodeAsked = false;
    if (current && encodeDue()) installBackground(current.sig, current.look, current.w, current.h, current.stage);
  }, 300);
}

/** Paints the stage `stage` live (`sig` its background signature, `look` its appearance part). */
function paintStageLive(sig: string, look: string, w: number, h: number, stage: StageCards) {
  if (liveStage?.look !== look) {
    const shown = installed?.look === look ? installed : null;
    liveStage = { look, stage: beginLiveStage(shown?.at ?? Date.now(), shown?.frost ?? []) };
    delete lastSig.live;
  }
  if (!changed("live", sig)) return;
  if (!stageLive.isConnected) $("main").prepend(stageLive);
  paintLiveStage(liveContext(w, h), liveStage.stage, w, h, stage);
  stageLive.style.display = "";
}

/** The live canvas prepared for the `w` x `h` workbench. It only grows, in steps of 512 device
 *  pixels, from the corner of #main, which clips it, so that a window resized keeps its size most
 *  frames: WebView2 draws a canvas resized every frame without the GPU and reads each picture drawn
 *  into it back from the GPU first. */
function liveContext(w: number, h: number): CanvasRenderingContext2D {
  const dpr = window.devicePixelRatio || 1;
  const grow = (need: number, have: number) => (need <= have ? have : Math.ceil(need / 512) * 512);
  const cw = grow(Math.round(w * dpr), stageLive.width);
  const ch = grow(Math.round(h * dpr), stageLive.height);
  if (stageLive.width !== cw || stageLive.height !== ch) {
    stageLive.width = cw;
    stageLive.height = ch;
  }
  place(stageLive, { x: 0, y: 0, w: cw / dpr, h: ch / dpr });
  const g = stageLive.getContext("2d")!;
  g.setTransform(dpr, 0, 0, dpr, 0, 0);
  g.clearRect(0, 0, w, h);
  return g;
}

function hideLiveStage() {
  if (stageLive.style.display === "none") return;
  stageLive.style.display = "none";
  stageLive.width = stageLive.height = 1;
  liveStage = null;
  delete lastSig.live;
}

/** Takes the live stage away two frames after the static background swapped in, so that it has
 *  been drawn; a stage changed again meanwhile keeps it. */
function handOffLiveStage() {
  if (stageLive.style.display === "none") return;
  const mine = ++handOff;
  requestAnimationFrame(() => requestAnimationFrame(() => {
    if (mine !== handOff) return;
    handOff = 0;
    if (installed?.sig === current?.sig) hideLiveStage();
  }));
}

/** The first live paint makes the GPU compile its programs (ANGLE on Windows: 60-100 ms in that
 *  frame, the first move of a drag or of a resize); once the first background is installed, the
 *  live stage is painted at rest over the same stage, while nothing moves, and taken away as a
 *  live stage is after a swap. */
function warmLiveStage() {
  if (!current || installed?.sig !== current.sig) return;
  paintStageLive(current.sig, current.look, current.w, current.h, current.stage);
  handOffLiveStage();
}

/** Runs `f` once the page is idle, within `timeout` ms (WebKitGTK may lack requestIdleCallback:
 *  then in a task of its own, after the frame being rendered). */
function whenIdle(f: () => void, timeout: number) {
  if (typeof window.requestIdleCallback === "function") window.requestIdleCallback(f, { timeout });
  else window.setTimeout(f, 0);
}

/** LizzieFrame.drawPonderingState: only ambient status depends on active pondering. An engine left
 *  unrestored after a borrow shows its cause and the way back instead (loadingStatusLines,
 *  java:7871-7890); a foreground engine still starting shows 引擎正在加载中 and one that failed
 *  引擎未成功加载 (loadingTextResourceKey, 7894-7915), with `details` for the card above the lines
 *  (engine/loading.ts); a retrying quick analysis replaces the shortcut hint (drawCommandString).
 *  While 野狐 AI 直连 history is browsed, its two lines say so and how to get back
 *  (java:8253-8256). Otherwise the engine's name, the core's analysis state
 *  (Java `StatusOverlay.state`: 自动分析中 / 分析中 / 已暂停) and what Space does now, left out
 *  while the record is analysed automatically (`StatusOverlay.hint`). `live` is whether that
 *  state analyses while the lines are the engine's own status, null for the other messages;
 *  `speed` the analysing engine's measured speed beside that state, as the title shows it;
 *  `otherSpace` what the line about Space says once the analysis is switched. */
function statusView(): { lines: string[]; live: boolean | null; speed: string; otherSpace?: string; details?: LoadingDetails } {
  const v = state.view;
  const hint = notice && notice.until > performance.now()
    ? notice.text
    : v?.quick.retrying ? t("LizzieFrame.quickAnalysis.retrying") : t("LizzieFrame.prompt.showControlsHint");
  if (v?.fox.browsing) return { lines: [t(v.fox.browsing_status_key), t("Fox.returnLive"), hint], live: null, speed: "" };
  const unrestored = v?.engine.unrestored;
  if (unrestored) {
    const reason = unrestored === "Stop" ? t("LizzieFrame.foregroundUnrestored.reason.stop") : t("LizzieFrame.foregroundUnrestored.reason.restore");
    return {
      lines: [
        format(t("LizzieFrame.display.foregroundUnrestored"), reason),
        format(t("LizzieFrame.display.foregroundUnrestoredAction"), t("Menu.restartCurrentEngine")),
        hint,
      ],
      live: null,
      speed: "",
    };
  }
  if (v?.engine.down) return { lines: [downTitle(v.engine.down), hint], live: null, speed: "", details: { kind: "down", down: v.engine.down } };
  const fg = v?.engine.foreground;
  if (fg?.startup) return { lines: [t("LizzieFrame.display.loading"), hint], live: null, speed: "", details: { kind: "loading", startup: fg.startup } };
  // LizzieFrame.statusEngineName: a cloud engine shows only its provider (compactDisplayNameForCommand).
  const cloud = fg ? v?.settings.engine.engines[fg.index]?.cloud?.provider : undefined;
  const engineName = cloud === "Zhizi" ? t("RemoteCompute.zhizi") : cloud === "Custom" ? t("RemoteCompute.custom") : fg?.name ?? t("LizzieFrame.noEngineText");
  // 棋类不符 (or 智子模型不适用): the engine's name and the state; the section above says which and
  // offers the way out.
  const mismatch = v?.engine.mismatch;
  if (fg && mismatch) {
    const title = product(mismatch.weight === null ? "categoryMismatchTitle" : "zhiziWeightMismatchTitle");
    return { lines: [engineName, title, hint], live: false, speed: "", details: { kind: "mismatch", mismatch, engine: fg.name } };
  }
  const status = v?.engine.status ?? "Paused";
  const spaceKeys = ["LizzieFrame.status.spaceToPause", "LizzieFrame.status.spaceToResume"];
  if (status !== "Analyzing") spaceKeys.reverse();
  const [space, otherSpace] = status === "AutoAnalyzing" ? [[], ""] : [[t(spaceKeys[0])], t(spaceKeys[1])];
  // 精析设置's analysis engine does not analyse this record (棋类不符, or it refused the rules): the
  // section above says why its automatic quick analysis does not run, and offers 精析设置.
  const unfit = v?.quick.unfit ?? null;
  return {
    lines: [
      // weightText: 跑谱贡献中 while the contribution runs (LizzieFrame.java:7548-7553).
      v?.contribution?.active ? t("LizzieFrame.weightText.contributing") : engineName,
      t(STATUS_KEYS[status]),
      ...space,
      hint,
    ],
    live: status !== "Paused",
    speed: searchSpeed(),
    otherSpace,
    ...(unfit ? { details: { kind: "unfit" as const, unfit, settings: () => void openAnalysisEngineSettings() } } : {}),
  };
}

const STATUS_KEYS: Record<AnalysisStatus, string> = {
  AutoAnalyzing: "LizzieFrame.status.autoAnalyzing",
  Analyzing: "LizzieFrame.status.analyzing",
  Paused: "LizzieFrame.status.paused",
};

/** The main board's scene for the view, with the hovered candidate (already gated by
 *  hoverAllowed) and its variation; the ReadBoard float board takes it with its own hover and,
 *  outside its edit mode, `at`: the main line's end the core projects (getCurOrMainEnd), whose
 *  stones, candidates, marks and Kata形势 replace the current position's. */
function boardScene(v: WorkbenchView, hovered: number | null, preview: PreviewVariation | null, at: FloatSceneView | null = null): BoardScene {
  const pos = v.position;
  const { width: cols, height: rows } = v.document.size;
  const firstChildId = nextOnLine(pos.node);
  const firstChild = firstChildId === undefined ? undefined : state.nodes.get(firstChildId);
  const suppress = humanSlDisplay(v) === "Suppress";
  const toPlay = at ? at.to_play : pos.to_play;
  const analysis = at ? at.analysis : v.analysis;
  const board = at ? at.board : v.board;
  return {
    cols,
    rows,
    stones: at ? at.stones : pos.stones,
    lastAction: at ? at.last_action : pos.last_action,
    toPlay,
    marks: pos.marks,
    nextMoves: pos.next_moves,
    nextMainMove: firstChild && !firstChild.pass && (firstChild.kind === "Black" || firstChild.kind === "White")
      ? pos.next_moves[0] ?? null : null,
    nextColor: pos.next_color,
    black: v.document.info.black,
    white: v.document.info.white,
    names: namesUnderBoard(v),
    // NameWinrates: the main board's own position only, not the float board's main-line end.
    nameWinrates: !at && v.settings.display.nameWinrates ? nameWinrates(v.statistics.reading) : null,
    labels: coordinateLook(v.settings.theme),
    snapshot: at ? at.snapshot : pos.snapshot,
    // The main line's end is on the main trunk.
    mainTrunk: at ? true : pos.main_trunk,
    trying: v.editing.trying,
    analysis,
    // isInPlayMode hides the move rank marks (BoardRenderer.moveOverlayOrder).
    overlay: v.game?.play_mode ? { ...board, ranks: [] } : v.tsumego?.mode === "Frame" ? { ...board, next_move: null } : board,
    display: v.whole_game.show_results ? { ...v.settings.display, suggestionWinrate: true, suggestionPlayouts: true, suggestionVariations: true } : v.settings.display,
    suggestionLimit: v.settings.engine.analysis.limitMaxSuggestion,
    unlimited: keptPoints(analysis),
    // 纯网络 in a 分析模式 game draws the candidates on the engine's turn (BoardRenderer.java:399-412).
    candidatesShown: v.whole_game.show_results || candidatesShownFor(toPlay) || (v.game?.kind === "Analysis" && v.game.pure_net && toPlay !== v.game.human),
    policy: boardUi.policy && !suppress,
    rawNetOn: v.rawNet !== null && !suppress,
    // A result for another position is never shown.
    rawNet: v.rawNet?.node === pos.node && !suppress ? v.rawNet : null,
    katago: !!v.engine.foreground?.katago,
    engine: !!v.engine.foreground,
    hovered,
    preview,
    ownership: suppress ? null : at ? endOwnership(v, at, hovered) : mainOwnership(v, hovered),
    score: v.score,
    mark: v.problems.mark,
    region: v.region,
    selecting: regionDrag(),
    focus: v.focus,
    tracking: v.settings.tracking,
    // 优先分析此点 (LizzieFrame.priorityMoveCoords) belongs to the current position only.
    priority: at ? [] : v.engine.priority_points,
    moveRect: null,
    forbidden: at ? at.forbidden_points : pos.forbidden_points,
    // In a game or an engine match a 禁手点 cannot be played: its tip says so.
    forbiddenRefused: !!v.game || !!v.engine_match,
    review: null,
    // The coach marks go on the main board only (BoardRenderer: boardIndex 0).
    coach: null,
    target: null,
  };
}

/** The main board's 禁手点 tip (`geo` null: the board is not shown): while the pointer rests on a
 *  禁手点 the board draws, beside that intersection. */
function mainForbiddenTip(scene: BoardScene, geo: BoardGeom | null) {
  const f = geo && !scene.preview ? forbiddenAt(scene.forbidden, pointerOn("main")) : null;
  const tip = f && geo
    ? {
      text: forbiddenText(f.kind, scene.forbiddenRefused),
      x: geo.x + geo.margin + f.point.x * geo.square,
      y: geo.y + (geo.marginY ?? geo.margin) + f.point.y * (geo.squareY ?? geo.square),
      clear: geo.square / 2,
    }
    : null;
  const key = JSON.stringify(tip);
  if (key === forbiddenTipKey) return;
  forbiddenTipKey = key;
  forbiddenTip = showBoardTip($("main"), tip);
}

/** mainOwnership for the float board's main-line end (FloatBoardRenderer.drawEstimate): 纯网络's
 *  and scoring as the main board, else Kata形势 on the main board of that node (its parent's
 *  until it has its own), the hovered candidate's own with 按选点显示评估. */
function endOwnership(v: WorkbenchView, at: FloatSceneView, hovered: number | null): OwnershipLayer | null {
  if (v.score || v.rawNet) return mainOwnership(v, null);
  const k = v.kata_estimate;
  if (!k.state.shown || !k.state.onMain) return null;
  const style = v.settings.display.kataEstimateStyle;
  const candidate = hovered !== null && hovered >= 0 ? at.analysis?.candidates.find((c) => c.order === hovered) : undefined;
  if (v.settings.display.useMovesOwnership && candidate?.ownership) return { ownership: candidate.ownership, style, source: "candidate" };
  return at.ownership ? { ownership: at.ownership, style, source: "estimate" } : null;
}

/** Whether `a` lies inside `b`. */
function within(a: Rect, b: Rect): boolean {
  return a.x >= b.x && a.y >= b.y && a.x + a.w <= b.x + b.w && a.y + a.h <= b.y + b.h;
}

/** The 胜率 panel's rectangle for AI 陪练's coach section during a game: the shown statistics strip
 *  and graph; where the training mode hides them, their place under the 提子 card as a card of its
 *  own, as wide as that card, when no shown panel takes it. None otherwise (a panel the user hid in
 *  边下边分析). */
function coachSlot(v: WorkbenchView, normal: Panels, P: Panels, cards: readonly Rect[]): CoachSlot | null {
  if (!humanSlGameActive(v)) return null;
  if (P.shown.stat && P.shown.graph) {
    const { stat: s, graph: g } = P;
    const rect = s.x === g.x && s.w === g.w && s.y + s.h === g.y ? { x: s.x, y: s.y, w: s.w, h: g.y + g.h - s.y } : g;
    return rect.w > 0 && rect.h > 0 ? { rect, own: false } : null;
  }
  if (humanSlDisplay(v) !== "Suppress") return null;
  const { stat: s, graph: g } = normal;
  const above = cards.find((r) => r.x < P.board.x && r.y <= P.captured.y + 1 && r.y + r.h <= s.y);
  if (!above || s.w <= 0) return null;
  const rect = { x: above.x, y: s.y, w: above.w, h: g.y + g.h - CARD_INSET - s.y };
  const free = PANEL_IDS.every((id) => {
    const r = id === "status" ? P.status : P[id];
    return !P.shown[id] || !r || r.x >= rect.x + rect.w || r.x + r.w <= rect.x || r.y >= rect.y + rect.h || r.y + r.h <= rect.y;
  });
  return rect.w > 0 && rect.h > 0 && free ? { rect, own: true } : null;
}

function render() {
  const v = state.view;
  if (!v) return;
  // The window chrome first: the toolbar's hidden groups take room from the workbench until it is
  // refreshed, so at a small window its refresh cannot wait for a workbench big enough to draw.
  if (changed("bottombar", `${$("bottombar").clientWidth}`)) layoutBottomBar($("bottombar"));
  renderToolbar();
  projectAnalysis(v);
  const title = workbenchTitle(v, version, historyByNode, state.nodes.get(v.position.node)?.parent ?? undefined);
  if (changed("title", `${title.text}\n${JSON.stringify(title.game)}\n${title.detail.join("\n")}`)) setWindowTitle(title);
  const main = $("main");
  const W = main.clientWidth;
  const H = main.clientHeight;
  // A committed appearance repaints every themed panel and the wallpaper (Config.readThemeVaule);
  // so does a change of the colour mode or of the stage.
  const look = `${window.devicePixelRatio}:${appearanceRevision()}:${stageRevision()}`;
  // A hidden window has no allocation yet; the window minimum is 520x400 (LizzieFrame.java:686).
  // A workbench the training bar leaves too small is not drawn: AI 陪练's coach section then goes
  // to the bar's popover.
  if (W < 100 || H < 100) {
    placeCoach(main, v, null, look);
    return;
  }
  const pos = v.position;
  const mode = presentation(v).format;
  const request = layoutRequest(v);
  const floating = mode === "FloatBoard";
  // A panel arrangement (a divider drag's draft while one is held, the edit session's draft in
  // 布局编辑模式) replaces the in-frame layout wherever it applies and fits; otherwise the format
  // shows as it is and the reason is reported. An edit session the layout no longer allows ends
  // first, and the workbench is laid out again without its edit bar. One that has changed nothing
  // without a committed arrangement shows the format itself with its arrangement's dividers.
  const edit = editArrangement(v, W, H, request, mode);
  if (edit.exited) return schedule();
  const held = dividerDraft();
  const shownArrangement = held ?? edit.arrangement;
  const geometry = workbenchGeometry({
    width: W,
    height: H,
    request,
    format: mode,
    arrangement: shownArrangement,
    dualStrip: dualStripHeight($<HTMLCanvasElement>("dualStatus").getContext("2d")!),
  });
  ({ dual, side } = geometry);
  arrangement = { applied: geometry.applied, fallback: geometry.fallback };
  const preview = edit.java && !held && geometry.applied ? geometry.layout : null;
  const normal = preview ? geometry.own : geometry.layout;
  // The cards (DESIGN.md 工作台卡片): every panel rectangle below is clipped to its card. 双引擎
  // has no side panels and no cards.
  const carded = preview ? cardLayout(normal, H) : geometry.cards;
  // Without an arrangement the format gets its extra dividers where edit mode could start (双引擎
  // has no panels, so never).
  const extra = carded && !shownArrangement && !layoutEditing() ? javaLayoutDividers(v, W, H, request, mode, normal) : null;
  const withDividers = carded ? (preview ? javaPreview(normal, carded.panels, preview) : extra ? { ...carded.panels, arranged: { dividers: extra.dividers } } : carded.panels) : geometry.panels;
  // 界面 > 面板 flags; holding X hides the tree, the list and the comment (Input.java:616-623), and
  // with them the dividers beside them (Java's own zones stay, as InFrameLeftoverDragHandles keeps
  // them while the key list shows).
  const controls = controlsShowing();
  panels = controls && withDividers.arranged
    ? { ...withDividers, arranged: { dividers: withDividers.arranged.dividers.filter((d) => !X_HIDES[d.upper] && !X_HIDES[d.lower]) } }
    : withDividers;
  const P = panels;
  // AI 陪练's coach section takes the 胜率 panel's rectangle (humansl/coach.ts): a card of its own
  // where the training mode hides that panel, the panel's contents in 边下边分析; in 实战后复盘 a
  // note says why the place is empty. Without room the training bar offers it over the board.
  const slot = dual || side || floating ? null : coachSlot(v, normal, P, carded?.cards ?? []);
  const coach = placeCoach(main, v, slot, look);
  if (changed("coachPopover", `${coachInPopover()}`)) schedule();
  const covered = coach.replacesGraph && slot ? slot.rect : null;
  const stage: StageCards = {
    cards: [...(carded?.cards ?? []), ...(coach.card ? [coach.card] : [])],
    dividers: (carded?.dividers ?? []).filter((d) => !covered || !within(d, covered)),
  };
  stageCards = stage;
  const size = `${W}x${H}:${look}`;
  // Edits change a node's position, marks or side to play in place: the revision moves on.
  const docSig = `${v.document.id}:${v.document.revision}:${pos.node}:${pos.line_end}:${pos.to_play}`;
  const background = `${size}:${mode}:${JSON.stringify(stage)}`;
  showStage(background, look, W, H, stage);
  for (const id of PANEL_IDS) {
    const shown = !dual && P.shown[id] && !(controls && (id === "tree" || id === "table" || id === "comment")) && !(covered && (id === "stat" || id === "graph"));
    const display = shown ? "" : "none";
    if ($(id).style.display !== display) $(id).style.display = display;
    // A pane at a card's corner takes the card's rounded corner.
    const radius = carded?.radii[id] ?? "";
    if (changed(`radius:${id}`, radius)) $(id).style.borderRadius = radius;
  }
  if (changed("mode", mode)) {
    $("board").style.display = floating ? "none" : "";
    $("board2").style.display = dual || mode === "Thinking" ? "" : "none";
    $("dualStatus").style.display = dual ? "" : "none";
    for (let k = 0; k < 4; k++) $(`quad${k}`).style.display = mode === "FourSub" ? "" : "none";
    // 双引擎模式's right board and 思考模式's raw board share the canvas: each repaints on entry.
    delete lastSig.board2;
    delete lastSig.raw;
  }
  // 布局编辑模式 leaves only the arrangement's dividers: the Java zones would commit panel sizes.
  // The extra dividers of the format as it is sit beside 默认's zones. A drag held on one of them
  // (the draft shown, nothing committed) ends once they no longer apply to the format as it is.
  const extraGone = held && !edit.arrangement && !layoutEditing() && editUnavailable() !== null;
  placeHandles(layoutEditing() ? null : P.handles, extraGone ? null : P.arranged?.dividers ?? null, shownArrangement && P.arranged ? dividerOwner(W, H, request, mode, shownArrangement) : extra?.owner ?? null);
  placeEdit(P, stage.cards, W, H, request, mode, P.arranged ? shownArrangement : null);
  // The system menu bar (macOS) holds whether 编辑面板布局… can start (its disabled reason); a resize
  // or a layout change alone publishes no view and takes no input, so the bar is brought up to date
  // whenever that availability changes.
  if (os === "mac" && changed("editInputs", JSON.stringify([W, H, request, mode, definition(v).arrangement, layoutEditing()]))
    && changed("editUnavailable", `${editUnavailable()}`)) refreshNativeMenu();

  // AI 陪练's 实战后复盘 (configureAnalysisVisuals): no candidates, winrate in the suggestions,
  // Kata形势, policy or heat map for the game; the committed display settings stay as they are.
  const training = humanSlDisplay(v);
  const target = v.tsumego?.target ?? null;
  const picking = !!target?.picking;
  if (changed("targetCursor", picking ? "picking" : "")) {
    $("board").style.cursor = $("board2").style.cursor = picking ? "crosshair" : "";
  }
  const base = boardScene(v, !picking && hoverAllowed(v) ? hoveredCandidate : null, picking ? null : hoveredVariation(v)?.preview ?? null);
  const scene = (picking ? null : reviewScene(base)) ?? {
    ...base,
    moveRect: picking ? null : moveRect(v, "main"),
    coach: humanSlGameActive(v) ? humanSlSession(v)!.feedback?.marks ?? null : null,
    target,
    proofFirst: proofFirst(v.tsumego),
  };
  const reviewSig = JSON.stringify(clickReviewReport());
  // 试下 changes which move numbers show without changing the position (tryPlay at the last move).
  const ui = `${boardUi.showBlack}:${boardUi.showWhite}:${boardUi.policy}:${v.game?.id ?? ""}:${v.game?.play_mode ?? ""}:${training ?? ""}:${v.editing.trying}`;
  const previewSig = scene.preview ? `${scene.preview.order}:${scene.preview.length}:${scene.preview.pv.length}:${panelPreview() ? JSON.stringify(scene.preview.pv) : ""}` : "";
  const scoreSig = v.score ? JSON.stringify(v.score) : "";
  const searchSig = JSON.stringify([v.region, scene.selecting, v.focus, v.settings.tracking, scene.priority]);
  // The board draws nothing of the stage: only its size and appearance (and the mode) repaint it.
  // The names' win rates and 棋盘坐标 are part of what it shows.
  const namesSig = `${scene.names}:${scene.nameWinrates?.black ?? ""}:${scene.labels.scale}:${scene.labels.bold}`;
  const targetSig = scene.target && scene.target.status !== "Outside" ? JSON.stringify(scene.target) : "";
  if (!floating && changed("board", `${size}:${mode}:${P.board.x},${P.board.y},${P.board.w},${P.board.h}:${docSig}:${analysisRevision}:${displaySig}:${ui}:${scene.hovered}:${previewSig}:${namesSig}:${layerSignature("main", scene.ownership)}:${scoreSig}:${scene.mark?.x},${scene.mark?.y}:${searchSig}:${JSON.stringify(scene.moveRect)}:${reviewSig}:${JSON.stringify(scene.coach)}:${targetSig}`)) {
    const g = prepare($("board"), P.board);
    const geo = mainGeom(v, P.board);
    boardReport = paintBoard(g, geo, P.board, scene);
  }
  mainForbiddenTip(scene, floating || picking ? null : mainGeom(v, P.board));
  // The sub boards and panels follow the current position, never a review.
  if (dual) {
    renderDual(v, dual, W, H, size, docSig, ui, scoreSig, scene);
    // No status lines here: the section stands above the main engine's strip on the left board.
    showLoadingDetails(statusView().details ?? null, { x: dual.left.x + 4, y: dualStripTop - 6, w: Math.min(dual.size - 8, 420), place: "board" });
  } else renderPanels(v, covered ? { ...P, shown: { ...P.shown, stat: false, graph: false } } : P, H, size, docSig, ui, base);
  if (side && mode === "Thinking") renderRawBoard(v, side.aux, size, docSig, scene);
  if (side && mode === "FourSub") renderQuads(v, side, size, docSig, ui, base);
  relayIndependent(v, {
    main: presentation(v).floatMain ? { scene: { ...scene, unlimited: [...scene.unlimited], moveRect: scene.review || picking ? null : moveRect(v, "independent") }, marginRatio: marginRatio(v) } : null,
    sub: floatSubScene(v, base),
  });
  relayFrame(v);
  relayHawkeye(v);
  relayCommentary(v);
}

/** The Normal-mode panels beside the main board: sub board, captured and statistics panels, the
 *  win-rate graph, the status lines, the variation tree, the comment and the 选点列表. */
function renderPanels(v: WorkbenchView, P: Panels, H: number, size: string, docSig: string, ui: string, scene: BoardScene) {
  const pos = v.position;
  const { width: cols, height: rows } = v.document.size;
  // LizzieFrame.isInPlayMode: the sub board, graph, statistics, comment and list show no analysis.
  const playMode = !!v.game?.play_mode;
  // An AI 陪练 game in 实战后复盘 shows no analysis on the sub board and in the list either.
  const noAnalysis = playMode || humanSlDisplay(v) === "Suppress";
  // The resting pointer freezes the sub board's variation for this position (no-refresh-on-sub).
  const over = subOver && v.settings.display.noRefreshOnSub;
  if (!over) subFrozen = null;
  else if (!subFrozen || subFrozen.node !== pos.node) subFrozen = { node: pos.node, analysis: v.analysis, revision: ++subFrozenRevision };
  const subScene = subBoardScene(v, scene, subAnalysis(v), subCandidate, subLength ?? subAutoplayLength(), over, v.settings.display.subBoard, 0);
  // SubBoardRenderer.java:221-222: the stones only.
  const sub: SubBoardScene = noAnalysis ? { ...subScene, analysis: null, heat: null, proof: null, candidatesShown: false, ownership: null } : subScene;
  // Panel rectangles follow the panel flags and separators, not just the size; hidden panels are
  // not drawn (their signatures keep what they last showed).
  const at = (r: Rect) => `${size}:${r.x},${r.y},${r.w},${r.h}`;
  if (P.shown.sub && changed("sub", `${at(P.sub)}:${docSig}:${analysisRevision}:${displaySig}:${ui}:${subCandidate}:${sub.length}:${over}:${subFrozen?.revision}:${sub.proof?.point.x},${sub.proof?.point.y}:${sub.proof?.side}:${layerSignature("sub", sub.ownership)}`))
    subReport = paintSubBoard(prepare($("sub"), P.sub), boardGeom(P.sub, cols, rows, SUB_MARGIN_RATIO), P.sub, sub);
  const ai = v.statistics;
  // A Gomoku record shows the session's 和棋归属 where a Go record shows its komi.
  const drawBias = gomokuRecord() ? v.draw_bias : null;
  if (P.shown.captured && changed("captured", `${at(P.captured)}:${docSig}:${v.komi}:${drawBias}:${v.engine.analysing}:${v.engine.rules_key}:${v.match_rules_caption}:${ai.ai_score_black}:${ai.ai_score_white}`)) {
    capturedReport = paintCaptured(prepare($("captured"), P.captured), P.captured, {
      toPlay: pos.to_play,
      blackCaptures: pos.black_captures,
      whiteCaptures: pos.white_captures,
      moveNumber: pos.move_number,
      komi: v.komi,
      drawBias,
      analysing: v.engine.analysing,
      rules: capturedCaption(v),
      aiScoreBlack: ai.ai_score_black,
      aiScoreWhite: ai.ai_score_white,
    });
  }
  // The click box is the caption on the canvas as it shows now: none while the panel is hidden;
  // shown again unchanged, the canvas keeps its last picture and so the box its last caption.
  captionBox = P.shown.captured ? capturedReport?.captionBox ?? null : null;
  const stat = statScene(v, historyByNode, (node) => state.nodes.get(node)?.parent ?? undefined);
  // drawMoveStatistics in play mode: the darkened strip with the human's clock.
  const playClock = v.game?.clock ? clockText(v.game.clock) : null;
  if (P.shown.stat && changed("stat", `${at(P.stat)}:${playMode ? `play:${playClock}` : JSON.stringify(stat)}`)) {
    if (playMode) paintPlayStat(prepare($("stat"), P.stat), P.stat, playClock);
    else statReport = paintStat(prepare($("stat"), P.stat), P.stat, stat);
  }
  const graphDisplay = v.settings.display;
  // Turning 显示鼠标悬停信息 off clears the hovered node (clearMouseOverWinrateGraph).
  if (!graphDisplay.mouseOverWinrateGraph) graphHover = null;
  const graphSettings = `${graphDisplay.winrateLine}:${graphDisplay.scoreLeadLine}:${graphDisplay.winrateGraphFill}:${graphDisplay.blunderBar}:${graphDisplay.initialMaxScoreLead}`;
  // 引擎对局 (isEngineOrPkGraphMode): a match, or a document that is an engine game
  // (Board.isPkBoard). The match's engines name the curves while it exists, else the record's players.
  const engineMatch = v.engine_match;
  const pkBoard = v.pk_board;
  const players = v.document.info;
  const engineGame =
    engineMatch || pkBoard
      ? {
          playing: matchPlaying(v),
          black: engineMatch ? sideName(engineMatch, true) : players.black || t("GameInfoDialog.black"),
          white: engineMatch ? sideName(engineMatch, false) : players.white || t("GameInfoDialog.white"),
          scoreSide: pkBoard?.score_side ?? null,
          // A Gomoku engine's score line is its 和棋率.
          drawRate: v.document.game_type === "Gomoku",
        }
      : null;
  const engineSig = engineGame ? `${engineGame.playing}:${engineGame.black}:${engineGame.white}:${engineGame.scoreSide}:${engineGame.drawRate}` : "";
  // The 胜率 panel (统计条) as it shows: in whichever column and layout mode places it, not hidden,
  // with room to draw (paintStat draws nothing narrower than 10 or lower than 5) and with the win
  // rates drawn (paintStat leaves them out where they do not fit, the bar alone remaining). While
  // it shows them, it reads the current move's values and the graph leaves them out.
  const panelShown = P.shown.stat && P.stat.w >= 10 && P.stat.h >= 5 && !(statReport?.winratesLeftOut ?? false);
  if (P.shown.graph && changed("graph", `${at(P.graph)}:${docSig}:${historyRevision}:${graphSettings}:${graphHover}:${playMode}:${engineSig}:${panelShown}`)) {
    // WinrateGraph suppressGraphContent: nothing plotted in play mode.
    const painted = paintGraph(prepare($("graph"), P.graph), P.graph, {
      nodes: state.nodes,
      current: pos.node,
      end: pos.line_end,
      history: playMode ? new Map() : historyByNode,
      display: graphDisplay,
      hover: playMode ? null : graphHover,
      suppressed: playMode,
      engineGame,
      panelShown,
    });
    graphReport = painted.report;
    graphHits = painted.hits;
  }
  const statusRect = P.status ?? { x: 0, y: P.ponderingY, w: P.board.x, h: H - P.ponderingY };
  const status = statusView();
  if (P.shown.status && changed("status", `${at(statusRect)}:${status.lines.join("|")}:${status.live}:${status.speed}`))
    statusReport = paintStatus(prepare($("status"), statusRect), statusRect, status.lines, status.live, status.speed, status.otherSpace ?? "");
  showLoadingDetails(status.details ?? null, P.shown.status ? { ...statusRect, place: "card" } : null);
  if (treeScrollFor !== docSig) {
    treeScroll = null;
    treeScrollFor = docSig;
  }
  if (treeSource !== state.nodes) {
    treeSource = state.nodes;
    treeRevision++;
  }
  const treeNumbers = v.settings.display.treeMoveNumbers;
  // The core's 错误节点 colours of every node (white ones omitted); they change with the analysis.
  const nodeColors = JSON.stringify(v.theme_nodes);
  const treeDisplay = v.settings.display;
  const fitBefore = treeFit(treeDisplay, v.document.id);
  const treeSettings = `${treeDisplay.scrollVariation}:${treeDisplay.maxTreeWidth}:${treeDisplay.ignoreOutOfWidth}:${fitBefore}`;
  if (P.shown.tree && changed("tree", `${at(P.tree)}:${docSig}:${treeRevision}:${nodeColors}:${treeNumbers}:${treeSettings}:${treeScroll?.top}:${treeScroll?.left}`)) {
    const colors = new Map(v.theme_nodes.map((n) => [n.node, n.color] as const));
    const scrolled = fitBefore ? null : paintTree(prepare($("tree"), P.tree), P.tree, state.nodes, state.root, pos.node, state.line, treeScroll, treeNumbers, colors, treeDisplay.maxTreeWidth);
    // setTreeMaxLimit marks the tree too wide; without 超过宽度依然使用滚动条 the whole tree is
    // then laid out in the panel instead.
    if (scrolled?.tooWide) markTreeTooWide(v.document.id, treeDisplay.maxTreeWidth);
    treeFitShown = treeFit(treeDisplay, v.document.id);
    // Not fitted now means not fitted before either: the scroll pane was drawn.
    const painted = treeFitShown ? paintTreeFit(prepare($("tree"), P.tree), P.tree, state.nodes, pos.node, state.line, treeNumbers, colors) : scrolled!;
    treeHits = painted.hits;
    treeView = painted.viewport;
    treeRowNumbers = painted.rowNumbers;
    treeMargin = painted.margin;
  }
  place($("comment"), P.comment);
  // 记录选点信息到评论中: Java's pane shows the summary its engine writes into the comment.
  // CommentDisplayRenderer: AI 解说 blocks leave the comment text and show as their own section;
  // the comment editor still edits the raw comment.
  const comment = playMode ? "" : (v.comment_with_analysis ?? pos.user_comment);
  const aiCommentary = playMode ? null : pos.ai_commentary;
  if (changed("comment", `${docSig}:${comment}:${aiCommentary}`)) renderCommentPanel($("commentText"), comment, aiCommentary);
  // 此手用时: the engine game's move being decided, after the comment.
  showMoveClock($("commentText"), playMode ? null : (v.engine_match?.move_clock ?? null));
  renderProblemPanel(v);
  place($("table"), P.table);
  if (P.shown.table && changed("table", `${at(P.table)}:${docSig}:${analysisRevision}:${historyRevision}:${mainTableSignature(v)}:${noAnalysis}`)) renderMainTable($("table"), noAnalysis ? { ...v, analysis: null } : v);
}

/** 思考模式's raw board (boardRenderer2 with order 2 and SHOW_RAW_BOARD, LizzieFrame.java:697-701;
 *  BoardRenderer.java:292-311, 368-418, 1056-1071): the position with its move numbers, ranks and
 *  marks; no candidates, next moves or variation, and the bottom coordinates instead of the names
 *  or the pure network line. */
function renderRawBoard(v: WorkbenchView, r: Rect, size: string, docSig: string, scene: BoardScene) {
  // A review shows on this board too (BoardRenderer.draw has no board check there).
  const raw: BoardScene = scene.review ? { ...scene, names: false } : {
    ...scene,
    names: false,
    candidatesShown: false,
    policy: false,
    rawNetOn: false,
    rawNet: null,
    nextColor: null,
    hovered: null,
    preview: null,
    ownership: mainOwnership(v, null),
    moveRect: null,
    // The coach marks belong to the main board only.
    coach: null,
    target: null,
    proofFirst: null,
  };
  if (changed("raw", `${size}:${r.x},${r.y},${r.w}:${docSig}:${analysisRevision}:${displaySig}:${layerSignature("raw", raw.ownership)}:${JSON.stringify(v.score)}:${raw.mark?.x},${raw.mark?.y}:${JSON.stringify(clickReviewReport())}`))
    rawReport = paintBoard(prepare($<HTMLCanvasElement>("board2"), r), mainGeom(v, r), r, raw);
}

/** 四方图模式's analysis: frozen while the pointer rests on its boards, for that position only. */
function quadAnalysis(v: WorkbenchView): NodeAnalysisView | null {
  return quadFrozen && quadFrozen.node === v.position.node ? quadFrozen.analysis : v.analysis;
}

/** SubBoardRenderer.setOrder / draw (SubBoardRenderer.java:158-165, 206-209): the first three
 *  sub boards always show their variation; the fourth keeps the heat maps and 仅棋盘棋子. */
function quadMode(v: WorkbenchView, k: number): SubBoardMode {
  return k === 3 ? v.settings.display.subBoard : "Variation";
}

/** 四方图模式's four sub boards (subBoardRenderer 1-4 with setOrder 0-3, LizzieFrame.java:687-696):
 *  each shows the candidate of its own index. */
function renderQuads(v: WorkbenchView, side: SidePanels, size: string, docSig: string, ui: string, scene: BoardScene) {
  const over = quadOver && v.settings.display.noRefreshOnSub;
  if (!over) quadFrozen = null;
  else if (!quadFrozen || quadFrozen.node !== v.position.node) quadFrozen = { node: v.position.node, analysis: v.analysis, revision: ++subFrozenRevision };
  const analysis = quadAnalysis(v);
  quads.forEach((q, k) => {
    const r = side.quadrants[k];
    const s = subBoardScene(v, scene, analysis, q.candidate, q.length, over, quadMode(v, k), k);
    const key = `quad${k}` as const;
    if (changed(key, `${size}:${r.x},${r.y},${r.w}:${docSig}:${analysisRevision}:${displaySig}:${ui}:${s.candidate}:${q.length}:${over}:${quadFrozen?.revision}:${s.proof?.point.x},${s.proof?.point.y}:${s.proof?.side}:${layerSignature(key, s.ownership)}`))
      q.report = paintSubBoard(prepare($<HTMLCanvasElement>(key), r), boardGeom(r, scene.cols, scene.rows, SUB_MARGIN_RATIO), r, s);
  });
}

/** 浮动小棋盘's scene (IndependentSubBoard's own SubBoardRenderer) while its window is shown: the
 *  sub-board mode with its own cursor, frozen while the pointer rests in it with no-refresh-on-sub. */
function floatSubScene(v: WorkbenchView, scene: BoardScene): SubBoardScene | null {
  if (!presentation(v).panels.float_sub_board) return null;
  const over = floatSub.over && v.settings.display.noRefreshOnSub;
  if (!over) floatSub.frozen = null;
  else if (!floatSub.frozen || floatSub.frozen.node !== v.position.node) floatSub.frozen = { node: v.position.node, analysis: v.analysis };
  return subBoardScene(v, scene, floatSub.frozen ? floatSub.frozen.analysis : v.analysis, floatSub.candidate, floatSub.length, over, v.settings.display.subBoard, 0);
}

/** The main window's client origin on the screen, read when the pointer enters 浮动主棋盘: its
 *  popups open at the pressed screen point, kept inside the main window. */
let clientOrigin = { x: 0, y: 0 };
/** A region selection pressed on 浮动主棋盘 is being dragged. */
let floatSelecting = false;

/** Pointer input from the floating boards. 浮动主棋盘 (IndependentMainBoard.java:308-443) is the main
 *  board's own input: hover, presses, release and wheel; 浮动小棋盘 steps its own cursor
 *  (IndependentSubBoard.java:361-420). An application-modal dialog or function search
 *  (ConfigDialog2's APPLICATION_MODAL) blocks them like the main window; leaving still clears. */
function independentInput(input: IndependentInput): void {
  const v = state.view;
  if (!v || (dialogOpen() && input.type !== "leave")) return;
  if (input.board === "Sub") {
    const analysis = floatSub.frozen && floatSub.frozen.node === v.position.node ? floatSub.frozen.analysis : v.analysis;
    switch (input.type) {
      case "press":
        pressSubCursor(v, floatSub, analysis, input.button);
        break;
      case "wheel":
        wheelSubCursor(v, floatSub, analysis, v.settings.display.subBoard, input.down);
        break;
      case "enter":
        floatSub.over = true;
        break;
      case "leave":
        // mouseExited: the pointer no longer rests and the whole variation shows again.
        floatSub.over = false;
        floatSub.frozen = null;
        floatSub.length = null;
        break;
    }
    return;
  }
  const picking = v.tsumego?.target?.picking;
  switch (input.type) {
    case "enter": {
      const win = getCurrentWindow();
      void Promise.all([win.innerPosition(), win.scaleFactor()]).then(([at, scale]) => (clientOrigin = at.toLogical(scale)));
      break;
    }
    case "hover": {
      if (picking) {
        pointerAt(null);
        if (rectPointer("independent", null)) schedule();
        hover(null);
        break;
      }
      const { width, height } = v.document.size;
      const x = Math.floor(input.fx + 0.5), y = Math.floor(input.fy + 0.5);
      const point = x >= 0 && y >= 0 && x < width && y < height ? { x, y } : null;
      // IndependentMainBoard.java:584-607: its own square, and the review ends off the point.
      if (!input.pressed) pointerAt(point);
      if (rectPointer("independent", point)) schedule();
      if (!boardPointerMoved(point !== null)) return;
      hoverAt(v, point);
      break;
    }
    case "leave":
      finishReplayBranch();
      if (!contextMenuOpen()) hover(null);
      if (rectPointer("independent", null)) schedule();
      pointerAt(null);
      break;
    case "press":
      // The window may still show the selection before the last click; clickTarget tells.
      if (!!input.targetVersion !== !!picking) return;
      // leftClickInScoreMode: while scoring a left press marks the point and nothing else runs.
      if (v.score && !picking) {
        if (input.button === 0 && input.point) scorePoint(input.point);
        return;
      }
      floatSelecting = pressBoard(input.point, input.button, input.detail, input.alt, input.sx - clientOrigin.x, input.sy - clientOrigin.y, input.onNames, input.targetVersion);
      break;
    case "select":
      // The window reports every selection press; only one that started a selection moves it.
      if (!floatSelecting) break;
      if (!input.end) {
        dragSelection(input.range, input.point);
        break;
      }
      floatSelecting = false;
      endSelection(input.range, input.point, input.click);
      break;
    case "release":
      if (!v.score) releaseBoard(input.point, input.button);
      break;
    case "wheel":
      if (!picking) stepMainVariationOrMove(input.down);
      break;
  }
}

/** 双引擎模式's right board (boardRenderer2): the main board's scene from the secondary engine's
 *  results; with no secondary engine or result only the position. */
function renderDual(v: WorkbenchView, d: DualPanels, W: number, H: number, size: string, docSig: string, ui: string, scoreSig: string, left: BoardScene) {
  const s = v.secondary;
  const allowed = !left.target?.picking && hoverAllowed(v);
  // A review shows on both boards (Lizzie.board.isMouseOnStone is the boards' common state).
  const scene: BoardScene = left.review ? left : {
    ...left,
    display: v.settings.display,
    candidatesShown: candidatesShownFor(left.toPlay),
    analysis: s?.analysis ?? null,
    // Move numbers belong to the position; without a secondary view nothing else is drawn.
    overlay: s?.board ?? { move_numbers: v.board.move_numbers, ranks: [], rank_corner: false, ranks_after_numbers: false, next_move: null, info_order_sample: v.board.info_order_sample },
    unlimited: NO_POINTS,
    // A result for another position is never shown.
    rawNet: s?.rawNet?.node === v.position.node ? s.rawNet : null,
    katago: !!v.engine.secondary?.katago,
    engine: !!v.engine.secondary,
    hovered: allowed ? hoveredCandidate2 : null,
    preview: left.target?.picking ? null : hoveredVariation(v, true)?.preview ?? null,
    ownership: secondaryOwnership(v, allowed ? hoveredCandidate2 : null),
    // The region and the tracked points are the main board's (boardRenderer only).
    region: null,
    selecting: null,
    focus: null,
    priority: [],
    // LizzieFrame.java:10160-10162: the right board's square is removed as soon as it is drawn.
    moveRect: null,
    // The coach marks belong to the main board only (BoardRenderer: boardIndex 0).
    coach: null,
    target: null,
    proofFirst: null,
  };
  const previewSig = scene.preview ? `${scene.preview.order}:${scene.preview.length}:${scene.preview.pv.length}` : "";
  // The names' win rates are the node's reading, as on the main board (BoardRenderer.drawName);
  // a reading change repaints the right board only while it draws the names.
  const namesDrawn = scene.names && !rawNetLineShown(scene);
  const namesSig = `${scene.names}:${namesDrawn ? scene.nameWinrates?.black ?? "" : ""}`;
  if (changed("board2", `${size}:${docSig}:${secondaryRevision}:${displaySig2}:${ui}:${scene.hovered}:${previewSig}:${namesSig}:${layerSignature("right", scene.ownership)}:${scoreSig}:${scene.mark?.x},${scene.mark?.y}:${JSON.stringify(clickReviewReport())}`))
    rightReport = paintBoard(prepare($("board2"), d.right), mainGeom(v, d.right), d.right, scene);
  // drawPonderingStateForExtraMode2 (LizzieFrame.java:6663-6719): each engine's name and 思考
  // state, then its visits and side-to-move win rate for this node when it has a result. The
  // secondary strip shows the secondary engine's own 思考 state (Java read the primary's), or why
  // it alone is paused: 棋类不符, or 智子模型不适用 when only its 智子 weight is not for the record.
  const fg = v.engine.foreground;
  const se = v.engine.secondary;
  const name = (text: string) => (text.length > 15 ? text.substring(0, 10) : text);
  const pondering = (on: boolean) => `${t("LizzieFrame.display.pondering")} ${on ? t("LizzieFrame.display.on") : t("LizzieFrame.display.off")}`;
  const result = (a: NodeAnalysisView | null | undefined) =>
    a && a.candidates.length ? `${t("LizzieFrame.visits")}${playouts(a.visits)} ${t("LizzieFrame.winrate")}${a.winrate.toFixed(1)}%` : null;
  const text1 = `${t("LizzieFrame.mainEngine")}${name(fg?.name ?? "")} ${pondering(v.engine.analysing)}${t("LizzieFrame.display.space")}`;
  const held = se?.mismatch === "Weight" ? "zhiziWeightMismatchShort" : "categoryMismatchShort";
  const text2 = se ? `${t("LizzieFrame.subEngine")}${name(se.name)} ${se.mismatch ? product(held) : pondering(se.analysing)}` : t("LizzieFrame.subEngine");
  const result1 = result(v.analysis);
  const result2 = result(s?.analysis);
  if (!changed("dualStatus", `${size}:${d.size}:${text1}:${text2}:${result1}:${result2}`)) return;
  const g = prepare($<HTMLCanvasElement>("dualStatus"), { x: 0, y: 0, w: W, h: H });
  // Each board's boxes start 8 px inside its left edge, in line with the cards' inset, stand 6 px
  // apart (a box reaches 4 px beyond its text on either side) and stay within the board's width.
  const bottom = d.left.y + d.size;
  const [leftEnd, rightEnd] = [d.left.x + d.size, d.right.x + d.size];
  const first = paintDualStrip(g, text1, d.left.x + 8, bottom, leftEnd);
  dualStripTop = first.top;
  const second = paintDualStrip(g, text2, d.right.x + 8, bottom, rightEnd);
  const third = result1 === null ? null : paintDualStrip(g, result1, d.left.x + 8 + first.width + 14, bottom, leftEnd);
  const fourth = result2 === null ? null : paintDualStrip(g, result2, d.right.x + 8 + second.width + 14, bottom, rightEnd);
  dualStatus = [first, second, third, fourth].filter((strip) => !!strip?.text).map((strip) => strip!.text);
}

/** No candidate is kept beyond 最大候选点数 on the right board (lastTimeUnlimited is the main
 *  board's). */
const NO_POINTS = new Set<string>();

// ------------------------------------------------------------------ acceptance probe

/** The client rectangle of the element `id` (a panel canvas), for the acceptance probe. */
function clientBox(id: string): Rect {
  const r = $(id).getBoundingClientRect();
  return { x: r.left, y: r.top, w: r.width, h: r.height };
}

/** uiReport's settingRows. */
function settingRowsReport() {
  const measure = document.createElement("canvas").getContext("2d")!;
  return [...document.querySelectorAll<HTMLElement>("[data-setting-target]")]
    .map((row) => ({ row, r: row.getBoundingClientRect() }))
    .filter(({ r }) => r.width > 0 && r.height > 0)
    .map(({ row, r }) => {
      const cut: string[] = [];
      for (const el of [row, ...row.querySelectorAll<HTMLElement>("*")]) {
        const style = getComputedStyle(el);
        if (el instanceof HTMLSelectElement) {
          measure.font = style.font;
          const room = el.clientWidth - parseFloat(style.paddingLeft) - parseFloat(style.paddingRight);
          for (const option of el.options) if (measure.measureText(option.text).width > room + 0.5) cut.push(option.text);
        } else if (style.display !== "inline" && !(el instanceof HTMLOptionElement) && el.scrollWidth > el.clientWidth + 1) cut.push(el.textContent ?? "");
      }
      return {
        target: row.dataset.settingTarget!,
        text: row.textContent ?? "",
        options: [...row.querySelectorAll("option")].map((o) => o.text),
        box: { x: r.left, y: r.top, w: r.width, h: r.height },
        cut,
      };
    });
}

/** Answers the acceptance channel's `{"query":"ui"}` with what the window shows. The event is only
 *  emitted by builds with the `acceptance` feature. */
function uiReport() {
  const active = document.activeElement as HTMLElement | null;
  return {
    title: document.title,
    /** The window bar's title: its game (players, result, file), whether it is cut, its tooltip
     *  and the bar's height. */
    windowBar: titleReport(),
    // `selected`: the text selected in a focused text field or text area; never a password or
    // other secret field's (`data-secret` keeps one secret while it is shown as text).
    focus: active ? {
      tag: active.tagName.toLowerCase(), id: active.id, className: active.className, key: active.dataset.key ?? null,
      selected: active instanceof HTMLInputElement && (active.type === "password" || "secret" in active.dataset) ? null
        : active instanceof HTMLTextAreaElement || active instanceof HTMLInputElement ? active.value.slice(active.selectionStart ?? 0, active.selectionEnd ?? 0) : null,
    } : null,
    menuOpen: menuOpen(),
    /** The menus as the macOS system menu bar has them, from the model on every system, and what
     *  the system menu bar shows once installed (macOS). */
    menuModel: menuModelReport(),
    nativeMenu: nativeMenuReport(),
    dialogs: [...document.querySelectorAll(".modal-box:not([hidden])")].map((box) => {
      const r = box.getBoundingClientRect();
      return {
        title: box.querySelector(".modal-title")?.textContent ?? "",
        // Form dialogs put their content straight into the box, after the title.
        body: box.querySelector(".modal-body")?.textContent
          ?? [...box.children].filter((el) => !el.classList.contains("modal-title")).map((el) => el.textContent ?? "").join(""),
        rect: { x: r.left, y: r.top, w: r.width, h: r.height },
        /** Where the scrolling content shows: below the title's bottom edge and above the footer's
         *  top edge (null without a title or footer row). */
        titleBottom: box.querySelector(".modal-title")?.getBoundingClientRect().bottom ?? null,
        footerTop: box.querySelector(":scope > .ds-footer")?.getBoundingClientRect().top ?? null,
        /** A message dialog's buttons in their order: which is the main one and which has the focus. */
        buttons: [...box.querySelectorAll<HTMLButtonElement>(":scope > .modal-buttons > button")]
          .map((b) => ({ text: b.textContent ?? "", primary: b.classList.contains("primary"), focused: b === document.activeElement })),
      };
    }),
    status: statusView().lines,
    /** 性能优化's benchmark output: the kept log and its box as shown. */
    benchmarkOutput: benchmarkOutputReport(),
    /** 引擎设置's in-place 停止: each control it turned into one (task, key, label, page). */
    setupStops: taskStopReport(),
    candidateCount: boardReport?.candidates.length ?? 0,
    hoveredCandidate,
    subBoardCandidateIndex: subCandidate,
    subBoardBranchLength: subLength,
    tableRowCount: tablesReport().main.rows.length,
    tableRows: tablesReport().main.rows,
    /** Both 选点列表 tables (cells as drawn, clicked / selected rows, the 独立选点列表's sort) and
     *  the frame window. */
    tables: { ...tablesReport(), window: frameReport() },
    /** The captured panel's rules caption as drawn (client coordinates): its text, whether it is
     *  the game's 本局规则 summary, its text box and the panel's box; null when no caption is drawn. */
    rulesCaption: ((box, v) => {
      if (!box || !v) return null;
      const r = $("captured").getBoundingClientRect();
      return {
        text: capturedCaption(v), match: !!v.match_rules_caption, x: r.left + box.x, y: r.top + box.y, w: box.w, h: box.h,
        panel: { x: r.left, y: r.top, w: r.width, h: r.height },
      };
    })(captionBox, state.view),
    /** The 规则面板 while it is open (engine/rules.ts rulesPanelReport). */
    rulesPanel: rulesPanelReport(),
    /** The 五子棋规则 panel while it is open (editing/gomoku.ts gomokuRulesReport). */
    gomokuRules: gomokuRulesReport(),
    /** 初始化设置 while it is open (onboarding/guide.ts guideReport). */
    onboarding: guideReport(),
    graphPointCount: graphReport?.pointCount ?? 0,
    /** What the graph drew, with its canvas's client box (`client`). */
    graph: graphReport && { ...graphReport, client: clientBox("graph") },
    statusLines: statusView().lines,
    /** The status lines as drawn (cut with "..." where they did not fit) and their client box. */
    statusDrawn: statusReport && { ...statusReport, box: clientBox("status") },
    /** The card above the status lines while the foreground engine starts or is down (engine/loading.ts). */
    engineLoading: loadingDetailsReport(),
    candidates: state.view?.analysis?.candidates.map((c) => ({ order: c.order, point: c.point, visits: c.visits, pvLength: c.pv.length })) ?? [],
    /** Client-area geometry so automation points at real board / sub-board / graph / table spots. */
    geometry: panels && state.view && (() => {
      const v = state.view!;
      const m = $("main").getBoundingClientRect();
      const g = mainGeom(v, panels.board);
      const s = boardGeom(panels.sub, v.document.size.width, v.document.size.height, SUB_MARGIN_RATIO);
      const tb = $("table").getBoundingClientRect();
      const ct = $("commentText").getBoundingClientRect();
      return {
        board: { x: m.left + g.x + g.margin, y: m.top + g.y + g.margin, square: g.square, margin: g.margin, size: g.size },
        sub: { x: m.left + s.x + s.margin, y: m.top + s.y + s.margin, square: s.square },
        graph: { x: m.left + panels.graph.x, y: m.top + panels.graph.y, w: panels.graph.w, h: panels.graph.h },
        table: { x: tb.left, y: tb.top, w: tb.width, h: tb.height },
        comment: { x: ct.left, y: ct.top, w: ct.width, h: ct.height },
      };
    })(),
    /** 布局: the current layout's id, its definition as shown (布局设置's draft of the selected
     *  layout while that dialog previews it), every layout with its name and whether a built-in
     *  one is modified, and 布局设置 itself (whether it is open, the selected layout, whether its
     *  draft differs from what it opened with, its list and the selected layout's draft). */
    layouts: state.view && {
      current: state.view.settings.layouts.current,
      definition: presentation(state.view),
      list: [
        ...state.view.settings.layouts.built_in.map((b) => ({ id: { BuiltIn: b.format }, name: null, modified: b.modified })),
        ...state.view.settings.layouts.custom.map((c) => ({ id: { Custom: c.id }, name: c.name, modified: false })),
      ],
      dialog: layoutSettingsReport(),
      /** 另存为新布局's name dialog: whether it asks, the name, whether 保存 takes a press. */
      saveAs: saveAsReport(),
    },
    /** 界面 > 面板 / 工具栏 (T18): the panels shown, their rectangles, the separator zones (panel
     *  coordinates), the X overlay and the toolbars' heights; the workbench's client box. */
    layout: panels && {
      workbench: clientBox("main"),
      shown: panels.shown,
      rects: { board: panels.board, captured: panels.captured, stat: panels.stat, graph: panels.graph, comment: panels.comment, tree: panels.tree, table: panels.table, sub: panels.sub, status: panels.status ?? null },
      handles: panels.handles,
      controls: controlsShowing(),
      topToolbar: $("toolbar").offsetHeight,
      bottomToolbar: $("bottombar").offsetHeight,
      /** The panel arrangement in effect, else null with why it does not apply (null fallback:
       *  there is no arrangement). */
      arrangement,
      /** The arrangement's in-column dividers (panel coordinates; `zone` is the pointer's area). */
      dividers: panels.arranged?.dividers ?? [],
      /** The workbench cards as painted. */
      cards: stageCards,
      /** 布局编辑模式: whether it is on, its draft (null: the Java layout), the Java layout's
       *  rectangles at this size, why it cannot start, and a held panel drag. */
      edit: editReport(),
    },
    /** The control or row function search located last (its 2.4 s highlight), if still shown. */
    located: (() => {
      const el = document.querySelector<HTMLElement>(".located");
      return el && { target: el.dataset.settingTarget ?? null, key: el.dataset.key ?? null, text: (el.textContent ?? "").trim().slice(0, 80) };
    })(),
    comment: $("commentText").textContent,
    moveField: $<HTMLInputElement>("moveInput").value,
    bottomBar: [...document.querySelectorAll<HTMLElement>("#bottombar .bb")].filter((b) => b.style.display !== "none").map((b) => b.getAttribute("aria-label") ?? b.textContent),
    /** The notices above the bottom bar shown now (整盘精析's, an empty record following its engine). */
    barNotices: [...document.querySelectorAll<HTMLElement>(".bar-notice")].map((n) => n.textContent),
    /** The top toolbar: one row or not, the controls its 更多 holds and whether that panel is open. */
    topToolbar: topToolbarReport(),
    editing: {
      placement: editing.placement,
      insert: editing.insert,
      markup: editing.markup,
      setupTool: editing.setupTool,
      commentEditing: commentEditing(),
      contextMenu: contextMenuItems(),
    },
    view: state.view ? { seq: state.view.seq, node: state.view.position.node, document: state.view.document.id } : null,
    tree: treeView && {
      top: treeView.top,
      left: treeView.left,
      vertical: !!treeView.vertical,
      horizontal: !!treeView.horizontal,
      /** Client point of the vertical bar's down arrow. */
      downArrow: (() => {
        const r = $("tree").getBoundingClientRect();
        return { x: Math.round(r.right - SCROLLBAR / 2), y: Math.round(r.top + treeView.viewH - ARROW / 2) };
      })(),
    },
    lastSound: state.lastSound,
    soundRequests: state.soundRequests,
    /** 落子声: what each sound plays (default, loading, imported file, unavailable) and the last
     *  sound started with its source and volume. */
    stoneSounds: stoneSoundReport(),
    /** 读秒声: each slot's status, request count and the last countdown sound started. */
    byoyomiSounds: byoyomiSoundReport(),
    recovery: recoveryReport(),
    /** 评论/问题手 panel (T13): page, side, sort, badge, rows and the board's marked move. */
    problems: problemsReport(),
    /** 超级鹰眼 (T15): the open windows, their titles and what each shows. */
    hawkeye: hawkeyeReport(),
    /** 批量分析 (T17): whether its settings dialog is shown and what the 进度表 window last drew. */
    batch: batchReport(),
    /** 独立棋局控制面板: whether it is shown and its buttons as the window last drew them. */
    controlPanel: controlPanelReport(),
    /** GTP 控制台: whether it is shown and what its window last reported. */
    gtpConsole: consoleReport(),
    /** 黑白胜率大字: whether it is open, what it was last sent and how often, and what it drew. */
    bigWinrate: bigWinrateReport(),
    /** 棋力评估 (T25): the dashboard, 详细数据 and HumanSL 40 progress dialogs as shown. */
    strength: strengthReport(),
    /** AI 陪练's coach section: its card on the workbench, 实战后复盘's note, the popover. */
    coach: coachReport(),
    /** Tsumego controls in their own client coordinates, or null when hidden. */
    tsumego: tsumegoPanelReport(),
    /** A problem picture's calibration layer: its step, grid, stones read, magnifier, guide and
     *  controls, and where the picture lies on the screen; null when none is open. */
    calibration: calibrationReport(),
    /** AI 解说 (T26): whether its window is open and what it shows, settings dialog included. */
    commentary: commentaryReport(),
    /** 跑谱贡献 (T36): the KataGo分布式训练 window as drawn, or null when it is closed. */
    contribution: contributionReport(),
    /** 远程算力's footer (智子 connections, 断开智子引擎, its note, the current engine) and the model
     *  refresh's host key refusal, or null when closed. */
    remoteCompute: remoteComputeReport(),
    /** 引擎设置's 引擎列表 while it shows: the catalog, the selection, its draft and whether it is
     *  unsaved, and the copy's name field after 复制. */
    engineList: engineListReport(),
    /** 在线棋谱's 野狐 tab (T30): what it last showed. */
    foxKifu: foxKifuReport(),
    /** 在线棋谱's 腾讯 tab: what it last showed. */
    tencentKifu: tencentKifuReport(),
    /** 在线棋谱's OGS tab: what it last showed. */
    ogsKifu: ogsKifuReport(),
    /** 在线棋谱 (the window, its 链接 and 弈客直播 tabs as drawn) and the 弈客 web window's title (T32). */
    online: onlineReport(),
    /** Visible menu, toolbar, bottom-bar and dialog controls with client-area centres, so
     *  automation clicks the real controls. */
    targets: [...document.querySelectorAll<HTMLElement>("[data-key], [data-name], #moveInput, .modal-box button")]
      .map((el) => ({ el, r: el.getBoundingClientRect() }))
      .filter(({ r }) => r.width > 0 && r.height > 0)
      .map(({ el, r }) => ({
        key: el.dataset.key ?? el.dataset.name ?? el.id ?? "",
        text: el.textContent ?? "",
        checked: el instanceof HTMLInputElement && (el.type === "checkbox" || el.type === "radio") ? el.checked : el.hasAttribute("aria-checked") ? el.getAttribute("aria-checked") === "true" : undefined,
        // A secret field shown as text (显示密码) still reports no value.
        value: (el instanceof HTMLInputElement && (el.type === "text" || el.type === "number") && !("secret" in el.dataset)) || el instanceof HTMLSelectElement ? el.value : undefined,
        placeholder: (el instanceof HTMLInputElement && el.placeholder) || undefined,
        disabled: el.classList.contains("disabled") || (el instanceof HTMLInputElement && el.disabled) || undefined,
        /** A button that does not take a press now (its own disabled state). */
        off: (el instanceof HTMLButtonElement && el.disabled) || undefined,
        invalid: el.classList.contains("invalid") || undefined,
        title: el.title || undefined,
        /** Its accessible name when it has its own (aria-label). */
        label: el.getAttribute("aria-label") || undefined,
        x: Math.round(r.left + r.width / 2),
        y: Math.round(r.top + r.height / 2),
        /** The control's box, and for a button whether its label runs past it (cut off). */
        w: Math.round(r.width),
        h: Math.round(r.height),
        overflows: (el instanceof HTMLButtonElement && el.scrollWidth > el.clientWidth + 1) || undefined,
      })),
    /** The settings rows shown (data-setting-target): their text and client box, and what is cut
     *  short in them: an element whose content is wider than its box, or a list item wider than
     *  its list's field. */
    settingRows: settingRowsReport(),
    /** What the boards draw (T10 display modes): `board` carries the coordinate labels, the best
     *  ring, unimportant circles, white badges, PV visits and the 下一手 详细 drawing. */
    display: {
      boardUi: { ...boardUi },
      rawNet: state.view?.rawNet ? { mode: state.view.rawNet.mode, node: state.view.rawNet.node, hasPolicy: !!state.view.rawNet.policy } : null,
      board: boardReport,
      /** The main board canvas's client box: `board`'s name and coordinate boxes are within it. */
      boardBox: clientBox("board"),
      sub: subReport && { ...subReport, candidateIndex: subCandidate },
      /** Kata形势 / 统计 / AI总评分 / 终局点目 (T11) and the captured panel's rules caption: what
       *  the panels and overlays drew. */
      information: {
        // Each with its canvas's client box (`client`).
        captured: capturedReport && { ...capturedReport, client: clientBox("captured") },
        stat: statReport && { ...statReport, client: clientBox("stat") },
        aiScore: state.view ? { black: state.view.statistics.ai_score_black === null ? null : aiScoreText(state.view.statistics.ai_score_black), white: state.view.statistics.ai_score_white === null ? null : aiScoreText(state.view.statistics.ai_score_white) } : null,
        kataEstimate: state.view ? { ...state.view.kata_estimate.state, hidden: state.view.kata_estimate.hidden, style: state.view.settings.display.kataEstimateStyle, mainBoard: boardReport?.estimate ?? null, subBoard: subReport?.ownership ?? null } : null,
        score: { overlay: boardReport?.score ?? null, result: state.view?.score?.result ?? null, dialog: scoreDialogReport() },
      },
      replay: {
        running: replaying(),
        length: boardReport?.preview && replaying() ? boardReport.preview.length : null,
      },
      /** The hovered variation is the 下一手 详细 one (actual move + next position's best PV). */
      nextMovePreview: boardReport?.preview?.order === -1,
      /** The 禁手点 tip shown on the main board: its text and client box. */
      forbiddenTip,
      /** Candidates kept beyond 最大候选点数 by lastTimeUnlimited ("x,y"). */
      keptBeyondLimit: [...keptPoints(state.view?.analysis ?? null)],
      tree: {
        numbers: state.view?.settings.display.treeMoveNumbers ?? false,
        drawn: treeRowNumbers.length,
        /** One number per row in the column at the panel's left (panel coordinates, ink boxes). */
        rowNumbers: treeRowNumbers,
        /** The first lane's left edge and the number column's right edge (0 without numbers). */
        margin: treeMargin,
        /** The whole tree in the panel; the node centres a click goes to (panel coordinates). */
        fit: treeFitShown,
        viewport: treeView,
        hits: [...treeHits].map(([k, node]) => ({ at: k, node })),
      },
      autoplay: autoplayReport(),
      /** 点击棋子回看: the pressed point, the shown node once looked up and the variation length. */
      clickReview: clickReviewReport(),
      /** 自由涂鸦: the open layer's pen, lines and place, or null. */
      painting: paintingReport(),
    },
    /** 双引擎 (T12): the current format, the right board's drawing, both boards' client
     *  geometry, the status strips as drawn, the secondary engine menu's title and the candidate
     *  windows. */
    dual: {
      mode: state.view ? definition(state.view).format : null,
      rightBoard: dual ? rightReport : null,
      geometry: (() => {
        const d = dual;
        const v = state.view;
        if (!d || !v) return null;
        const m = $("main").getBoundingClientRect();
        const at = (r: Rect) => {
          const g = mainGeom(v, r);
          return { x: m.left + g.x + g.margin, y: m.top + g.y + g.margin, square: g.square, margin: g.margin, size: g.size };
        };
        return { left: at(d.left), right: at(d.right) };
      })(),
      status: dual ? dualStatus : [],
      menu2Title: secondaryMenuTitle(),
      frames: framesReport(),
    },
    /** Layout modes (T18): the presented mode, the floating windows and 浮动小棋盘's cursor, 思考模式's
     *  raw board and 四方图模式's sub boards as drawn, with client rectangles and their grids'
     *  client origin and spacing, and 双引擎模式's two boards. */
    modes: (() => {
      const v = state.view;
      if (!v) return null;
      const m = $("main").getBoundingClientRect();
      const client = (r: Rect) => ({ x: Math.round(m.left + r.x), y: Math.round(m.top + r.y), w: r.w, h: r.h });
      const grid = (g: BoardGeom) => ({ x: m.left + g.x + g.margin, y: m.top + g.y + g.margin, square: g.square, stoneRadius: g.stoneRadius });
      const { width: cols, height: rows } = v.document.size;
      const mode = presentation(v).format;
      const s = side;
      return {
        mode,
        independent: independentReport(),
        readboardFloat: floatBoardReport(),
        floatSub: { candidateIndex: floatSub.candidate, length: floatSub.length, over: floatSub.over },
        rawBoard: s && mode === "Thinking" ? { rect: client(s.aux), grid: grid(mainGeom(v, s.aux)), drawn: rawReport } : null,
        quads: s && mode === "FourSub"
          ? quads.map((q, k) => ({ rect: client(s.quadrants[k]), grid: grid(boardGeom(s.quadrants[k], cols, rows, SUB_MARGIN_RATIO)), candidateIndex: q.candidate, length: q.length, drawn: q.report }))
          : null,
        board: panels && mode !== "FloatBoard" ? client(panels.board) : null,
        boardGrid: panels && mode !== "FloatBoard" ? grid(mainGeom(v, panels.board)) : null,
        subGrid: panels?.shown.sub ? grid(boardGeom(panels.sub, cols, rows, SUB_MARGIN_RATIO)) : null,
        dual: dual && { left: client(dual.left), right: client(dual.right) },
      };
    })(),
  };
}

// ------------------------------------------------------------------ boot

async function boot() {
  // Views published before the snapshot is applied are held back, then applied with it in the
  // order the core built them: one built before the snapshot carries its own one-shot parts
  // (engine failures, outcomes, sounds, notices), and one built after it a later tree.
  let early: WorkbenchView[] | null = [];
  await onView((v) => (early ? early.push(v) : apply(v)));
  const [first, displayed] = await Promise.all([snapshot(), appVersion()]);
  version = displayed;
  setLanguage(first.settings.active_language);
  buildMenubar($("menubar"));
  await mountWindowBar($("menubar"));
  buildToolbar($("toolbar"));
  buildBottomBar($("bottombar"));
  mountSetupBanner();
  bindProblemPanel();
  bindPointer();
  bindPanels(schedule);
  bindEditLayout(schedule);
  bindTsumegoPanel(schedule);
  bindCommentEditor($("commentText"));
  bindCaptureSurface(() => panels && { panels, width: $("main").clientWidth, height: $("main").clientHeight, background: backgroundUrl }, render);
  await Promise.all([
    loadImages(["board.png", "heatmap.png"]),
    document.fonts.load('12px "Lizzie Winrate"'),
    startAppearance(first),
    stageReady,
  ]);
  onAppearanceChange(schedule);
  onStageChange(schedule);
  subscribe(schedule);
  bindScoreDialog(() => (panels ? $("board").getBoundingClientRect() : null));
  startTitleUpdates(schedule);
  // F, holding Z, 延迟显示候选点 and T repaint both boards at once.
  onBoardUiChange(schedule);
  // 设置最大宽度 confirmed: the tree is laid out again even with the same width.
  onTreeTooWideCleared(schedule);
  // An open 布局设置 dialog's draft relays out the workbench and the floating boards.
  onPresentationChange(schedule);
  // A region selection being dragged, and the lit region buttons.
  onRegionUiChange(schedule);
  bindClickReview(schedule);
  bindAutoplayHost({
    target: () => (state.view ? hoveredVariation(state.view)?.target ?? null : null),
    repaint: schedule,
  });
  bindReplayHost({
    target: () => (state.view ? hoveredVariation(state.view)?.target ?? null : null),
    repaint: schedule,
  });
  bindTables({
    // handleTableClick sets mouseOverCoordinate (LizzieFrame.java:14665-14691): a candidate's point
    // shows that candidate; the actual move outside the candidates is the 下一手 详细 point, which
    // previews it followed by the next position's variation (BoardRenderer.mouseOveredMove).
    showVariation: (point, proof) => {
      const v = state.view;
      if (!point || !v) return hover(null);
      if (proof) {
        const first = proofFirst(v.tsumego);
        return hover(first?.x === point.x && first.y === point.y ? PROOF_MOVE : null);
      }
      // In 双引擎模式 the point is shared: the right board shows the secondary engine's candidate.
      const doubleEngine = definition(v).format === "DoubleEngine";
      const at = (c: { point: Point | null }) => c.point?.x === point.x && c.point.y === point.y;
      if (v.analysis?.candidates.some(at) || (doubleEngine && v.secondary?.analysis?.candidates.some(at))) return hover(`${point.x},${point.y}`);
      const next = nextMoveTarget(v) ?? (doubleEngine ? nextMoveTarget(v, v.secondary?.board ?? null) : null);
      hover(next && next.x === point.x && next.y === point.y ? NEXT_MOVE : null);
    },
    variations: () => {
      const v = state.view;
      const shown = (right: boolean) => {
        const variation = v ? hoveredVariation(v, right) : null;
        return variation?.preview ? { ...variation.target, length: variation.preview.length } : null;
      };
      return { left: shown(false), right: v && definition(v).format === "DoubleEngine" ? shown(true) : null };
    },
    repaint: schedule,
  });
  await onUnavailable(() => unavailable());
  // The function search report reads the whole catalog from the core, so the reply waits for it.
  await listen("acceptance-probe", async () => {
    const functionSearch = await functionSearchReport().catch((e: unknown) => ({ error: String(e) }));
    await invoke("acceptance_ui_report", { report: { ...uiReport(), functionSearch } });
  });
  await startAutoSave();
  window.addEventListener("resize", schedule);
  for (const v of [...early, first].sort((a, b) => a.seq - b.seq)) apply(v);
  early = null;
  render();
  // macOS: the menus go to the system menu bar once the first view is in; the start-up menu serves
  // until then.
  if (os === "mac") void installNativeMenu().catch(() => console.error("system menu bar failed"));
  await startFrame(schedule);
  await startHawkeye(schedule);
  await startCommentary();
  await startIndependent(independentInput, schedule);
  await startFloatBoard(boardScene);
  await startBatchTable();
  await startFoxKifu();
  await startTencentKifu();
  await startOgsKifu();
  await startOnline();
  await getCurrentWindow().show();
  // Lizzie.java:1020-1029: the GTP console and the control panel shown at the last exit open over
  // the shown workbench.
  await startConsole();
  startLoadingDetails();
  await startControlPanel();
  await startBigWinrate();
  await getCurrentWindow().setFocus();
  schedule();
  // A first use, or one left midway (the guide's progress in the settings): the guide opens over the
  // shown workbench at the step reached, once a start-up notice shown with it is closed
  // (startNotices.ts). The reopened guide's language change brings it back once at the step it
  // restarted from.
  await startNoticesClosed();
  if (first.settings.onboarding.state === "InProgress") openGuide(false);
  else if (first.settings.onboarding_reopen) {
    const at = first.settings.onboarding_reopen;
    await run({ type: "SetOnboardingReopen", step: null });
    openGuide(true, at);
  }
}

// A start-up failure must not leave the hidden window invisible forever.
boot().catch(async (e) => {
  console.error("start-up failed");
  await getCurrentWindow().show();
  message("LizzieYzy Next", e instanceof Error ? `${e}\n${e.stack ?? ""}` : errorText(e), "error");
});
