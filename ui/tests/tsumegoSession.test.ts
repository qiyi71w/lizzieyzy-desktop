// 死活分析 in the interface: what the bar and the board show of the core's session view
// (ui/src/tsumego/model.ts) in 死活围墙 and 局部研究, leaving a session with unsaved 原题面 for another
// action (ui/src/tsumego/exitGuard.ts), the bar's words in every language and the 棋类 judgement of
// 死活题 and 局部研究. Run with `npm test`.
import assert from "node:assert/strict";
import { test } from "node:test";
import type { Command, CommandResult, TsumegoMode, TsumegoPreviewView, TsumegoSessionView, TsumegoStudyView } from "../src/contract/generated.ts";
import { unavailableReason } from "../src/availability/table.ts";
import { productIn, tIn } from "../src/i18n/index.ts";
import productStrings from "../src/i18n/productStrings.json" with { type: "json" };
import { autoAttacker, balanceRefusal, enterRefusal, frameGhost, frameKomi, noteOutlived, readStudyDepth, readStudyKomi, sessionNotes, studyKomiBadge } from "../src/tsumego/model.ts";
import { analysisSide, frozenFrameMoves, proofFirst } from "../src/tsumego/model.ts";
import type { NodeAnalysisView } from "../src/contract/generated.ts";
import { dispatchLeavingTsumego } from "../src/tsumego/exitGuard.ts";
import "../src/availability/text.ts";
import "../src/tsumego/text.ts";
import "../src/tsumego/calibration/text.ts";

const LANGUAGES = ["ZhCn", "ZhTw", "EnUs", "JaJp", "KoKr", "ThTh"] as const;

const READY: TsumegoPreviewView = {
  status: "Ready",
  ghost_stones: [null, "White", "Black", null],
  attacker: "White",
  to_play: "Black",
  komi: -12.5,
  no_room: [],
  problem_points: [{ x: 0, y: 0 }],
  ko_threat_points: [{ x: 1, y: 0 }],
};

function session(patch: Partial<TsumegoSessionView> = {}): TsumegoSessionView {
  return {
    mode: "Frame",
    phase: "Editing",
    board_size: { width: 2, height: 2 },
    problem_to_play: "Black",
    problem_stone_count: 1,
    problem_dirty: false,
    frame: { toPlay: "Keep", attacker: "Auto", koThreat: "Both", wallDistance: 2, allowBoxOnly: false },
    wall_distance_min: 1,
    wall_distance_max: 16,
    preview: READY,
    applied: null,
    has_variations: false,
    origin_komi: 7.5,
    study: null,
    study_kept: false,
    target: null,
    reading: null,
    ...patch,
  };
}

const ANALYZING = session({
  phase: "Analyzing",
  preview: null,
  applied: { attacker: "Black", to_play: "White", komi: 3.5, no_room: ["White"], allow_box_only: false, problem_points: [], ko_threat_points: [] },
});

test("the frame preview shows only in 编题态, while 围墙预览 is on and a frame can be built", () => {
  assert.deepEqual(frameGhost(session(), true), { stones: READY.ghost_stones, koThreats: READY.ko_threat_points });
  assert.equal(frameGhost(session(), false), null);
  assert.equal(frameGhost(session({ preview: { status: "EmptyBoard" } }), true), null);
  assert.equal(frameGhost(ANALYZING, true), null);
  assert.equal(frameGhost(null, true), null);
});

test("the bar says why no frame can be built and which side's ko threats found no room, nothing when it builds", () => {
  assert.deepEqual(sessionNotes(session()), []);
  assert.deepEqual(sessionNotes(session({ preview: { status: "EmptyBoard" } })), [{ key: "tsumegoEmptyProblem", args: [] }]);
  assert.deepEqual(sessionNotes(session({ preview: { status: "AllEdgesTouched", attacker: "Black" } })), [{ key: "tsumegoAllEdgesTouched", args: [] }]);
  assert.deepEqual(sessionNotes(session({ preview: { status: "InvalidWallDistance", min: 1, max: 6 } })), [{ key: "tsumegoWallDistanceRange", args: [1, 6] }]);
  assert.deepEqual(sessionNotes(session({ preview: { status: "InvalidWallDistance", min: 1, max: 0 } })), [{ key: "tsumegoBoardTooSmall", args: [] }]);
  assert.deepEqual(sessionNotes(session({ preview: { ...READY, no_room: ["White", "Black"] } as TsumegoPreviewView })), [
    { key: "tsumegoNoRoomWhite", args: [] },
    { key: "tsumegoNoRoomBlack", args: [] },
  ]);
  assert.deepEqual(sessionNotes(ANALYZING), [{ key: "tsumegoNoRoomWhite", args: [] }]);
});

test("自动检测 shows the attacker it resolved to, in 编题态 from the preview and in 分析态 from the frame in use", () => {
  assert.equal(autoAttacker(session()), "White");
  assert.equal(autoAttacker(session({ preview: { status: "AllEdgesTouched", attacker: "Black" } })), "Black");
  assert.equal(autoAttacker(session({ preview: { status: "EmptyBoard" } })), null);
  assert.equal(autoAttacker(ANALYZING), "Black");
  assert.equal(autoAttacker(session({ frame: { ...session().frame, attacker: "Black" } })), null);
  assert.equal(frameKomi(session()), -12.5);
  assert.equal(frameKomi(ANALYZING), 3.5);
  assert.equal(frameKomi(session({ preview: { status: "EmptyBoard" } })), null);
});

test("死活题 on a board too small for any frame says so in every language; every other position enters", () => {
  const tooSmall = enterRefusal({ kind: "BoardTooSmall", min: 1, max: 0 });
  assert.deepEqual(tooSmall, { key: "tsumegoBoardTooSmall", args: [] });
  assert.equal(enterRefusal({ kind: "EditingEmpty" }), null);
  assert.equal(enterRefusal({ kind: "EditingLocal" }), null);
  // Stones on all four edges: 局部研究, whose bar shows how to mark a region.
  assert.equal(enterRefusal({ kind: "LocalStudy" }), null);
  for (const language of LANGUAGES) assert.notEqual(productIn(language, tooSmall!.key), tooSmall!.key, `${tooSmall!.key} in ${language}`);
});

const STUDY: TsumegoStudyView = {
  regions: [],
  depth: 8,
  to_play: "Black",
  origin_to_play: "Black",
  komi: 7.5,
  komi_locked: false,
  balancing: false,
  balance_unavailable: null,
};

test("局部研究 guides the first region, then says nothing; 死活围墙's frame notes have no place in it", () => {
  const studying = (study: Partial<TsumegoStudyView>) => session({ mode: "LocalStudy", phase: "Analyzing", preview: null, study: { ...STUDY, ...study } });
  assert.deepEqual(sessionNotes(studying({})), [{ key: "tsumegoStudyHint", args: [] }]);
  assert.deepEqual(sessionNotes(studying({ regions: [{ from: { x: 0, y: 0 }, to: { x: 1, y: 1 } }] })), []);
});

test("a refused 分析 or mode switch leaves its note only while the session still gives that reason", () => {
  const empty = { key: "tsumegoEmptyProblem", args: [] };
  // 分析 on an empty 原题面: the note stays while the preview says the same, and goes once stones
  // make the frame build or the preview gives another reason.
  assert.equal(noteOutlived(empty, session({ preview: { status: "EmptyBoard" } })), false);
  assert.equal(noteOutlived(empty, session()), true);
  assert.equal(noteOutlived(empty, session({ preview: { status: "InvalidWallDistance", min: 2, max: 1 } })), true);
  // A frame refused while analysing is the answer to that action: it stays until the next.
  assert.equal(noteOutlived({ key: "tsumegoWallDistanceRange", args: [2, 6] }, ANALYZING), false);
  // 请先框选 stays until the study has an area; other notes (a rebuilt frame) are not about state.
  const needs = { key: "tsumegoStudyNeedsRegion", args: [] };
  const studying = (study: Partial<TsumegoStudyView>) => session({ mode: "LocalStudy", phase: "Analyzing", preview: null, study: { ...STUDY, ...study } });
  assert.equal(noteOutlived(needs, studying({})), false);
  assert.equal(noteOutlived(needs, studying({ regions: [{ from: { x: 0, y: 0 }, to: { x: 1, y: 1 } }] })), true);
  assert.equal(noteOutlived({ key: "tsumegoVariationsReset", args: [] }, session()), false);
});

test("a locked 平衡贴目 shows beside the game komi, the game komi shows nothing", () => {
  assert.equal(studyKomiBadge(STUDY, 7.5), null);
  const badge = studyKomiBadge({ ...STUDY, komi: 26.5, komi_locked: true }, 7.5)!;
  assert.equal(productIn("ZhCn", badge.key, ...badge.args), "平衡贴目 26.5（原 7.5）");
  assert.equal(productIn("EnUs", badge.key, ...badge.args), "Balanced komi 26.5 (was 7.5)");
});

test("平衡贴目 is greyed with the reason for the engine in every language, and works with KataGo", () => {
  assert.equal(balanceRefusal(STUDY), null);
  for (const reason of ["NoEngine", "NotKataGo"] as const) {
    const key = balanceRefusal({ ...STUDY, balance_unavailable: reason })!;
    for (const language of LANGUAGES) assert.notEqual(productIn(language, key), key, `${key} in ${language}`);
  }
  assert.notEqual(balanceRefusal({ ...STUDY, balance_unavailable: "NoEngine" }), balanceRefusal({ ...STUDY, balance_unavailable: "NotKataGo" }));
});

test("a typed 手数深度 is a whole number from 1 to 999 and a typed komi a half point within ±150", () => {
  for (const [raw, value] of [["1", 1], [" 12 ", 12], ["+999", 999]] as const) assert.deepEqual(readStudyDepth(raw), { ok: true, value }, raw);
  for (const raw of ["", "0", "1000", "4.5", "-3", "abc", "1e2"]) assert.deepEqual(readStudyDepth(raw), { ok: false, note: { key: "tsumegoDepthRange", args: [1, 999] } }, raw);
  for (const [raw, value] of [["7.5", 7.5], ["-26.5", -26.5], ["0", 0], ["150", 150], [".5", 0.5]] as const) assert.deepEqual(readStudyKomi(raw), { ok: true, value }, raw);
  for (const raw of ["", "7.3", "150.5", "-151", "x", "Infinity", "1e1"]) assert.deepEqual(readStudyKomi(raw), { ok: false, note: { key: "tsumegoKomiRange", args: [-150, 150] } }, raw);
});

// The six actions that end a session (the core's cross-action triggers). Only their kind matters
// here; the core answers for them.
const ACTIONS: [string, Command][] = [
  ["打开棋谱", { type: "ChooseAndOpenRecord" } as Command],
  ["新建棋盘", { type: "Edit", op: { op: "NewBoard" } } as Command],
  ["切换棋类", { type: "Edit", op: { op: "SetGameType" } } as Command],
  ["人机对局", { type: "Game", op: { type: "Start" } } as Command],
  ["引擎对战", { type: "Match", op: { type: "StartToolbar" } }],
  ["AI 陪练", { type: "HumanSl", op: { type: "Start" } } as Command],
];

const SESSION_DOC = 7;
const RESTORED_DOC = 3;
const ASKED = { session: 2, revision: 5 };
const EXIT: Command = { type: "Tsumego", op: { op: "Exit", discard: ASKED } };

/** A core with a session whose 原题面 is unsaved: an action asks about the problem as it stands,
 *  in `mode`; an exit answered for that problem restores RESTORED_DOC, and the action then runs.
 *  `edited` changes the problem while the user is being asked (the question was open in another
 *  window). Records what was sent and the mode each question was asked in. */
function core(answer: boolean, edited = false, mode: TsumegoMode = "Frame") {
  const sent: [Command, number | null][] = [];
  const asked: TsumegoMode[] = [];
  let exited = false;
  let problem = ASKED;
  const io = {
    dispatch: async (command: Command, record: number | null): Promise<CommandResult> => {
      sent.push([command, record]);
      if (command.type === "Tsumego" && command.op.op === "Exit") {
        const discard = command.op.discard;
        if (discard?.session !== problem.session || discard.revision !== problem.revision) return { type: "TsumegoNeedsDiscardConfirmation", problem, mode };
        exited = true;
        return { type: "Done" };
      }
      return exited ? { type: "Done" } : { type: "TsumegoNeedsDiscardConfirmation", problem, mode };
    },
    confirmLeave: async (_command: Command, askedIn: TsumegoMode) => {
      asked.push(askedIn);
      if (edited) problem = { ...problem, revision: problem.revision + 1 };
      return answer;
    },
    replacedBy: () => (exited ? RESTORED_DOC : null),
  };
  return { io, sent, asked: () => asked.length, askedIn: () => asked, exited: () => exited };
}

test("the question before another action is asked in the mode the session is in", async () => {
  for (const mode of ["Frame", "LocalStudy"] as const) {
    const c = core(false, false, mode);
    await dispatchLeavingTsumego(ACTIONS[0][1], SESSION_DOC, c.io);
    assert.deepEqual(c.askedIn(), [mode]);
  }
});

test("declining to drop unsaved 原题面 keeps the session and drops each of the six actions", async () => {
  for (const [name, action] of ACTIONS) {
    const c = core(false);
    const result = await dispatchLeavingTsumego(action, SESSION_DOC, c.io);
    assert.equal(result.type, "TsumegoNeedsDiscardConfirmation", name);
    assert.equal(c.asked(), 1, name);
    assert.ok(!c.exited(), name);
    assert.deepEqual(c.sent, [[action, SESSION_DOC]], `${name}: no exit, no second attempt`);
  }
});

test("agreeing ends the session without keeping 原题面, then each action runs on the restored record", async () => {
  for (const [name, action] of ACTIONS) {
    const c = core(true);
    const result = await dispatchLeavingTsumego(action, SESSION_DOC, c.io);
    assert.equal(result.type, "Done", name);
    assert.ok(c.exited(), name);
    assert.deepEqual(c.sent, [[action, SESSION_DOC], [EXIT, null], [action, RESTORED_DOC]], name);
  }
  // A command of no record stays of no record.
  const c = core(true);
  await dispatchLeavingTsumego(ACTIONS[0][1], null, c.io);
  assert.deepEqual(c.sent.at(-1), [ACTIONS[0][1], null]);
});

test("an answer given after 原题面 changed drops neither the newer problem nor runs the action", async () => {
  for (const [name, action] of ACTIONS) {
    const c = core(true, true);
    const result = await dispatchLeavingTsumego(action, SESSION_DOC, c.io);
    assert.equal(result.type, "TsumegoNeedsDiscardConfirmation", name);
    assert.ok(!c.exited(), `${name}: the session stays`);
    assert.deepEqual(c.sent.map(([command]) => command), [action, EXIT], `${name}: the action is not sent again`);
  }
});

test("returning, switching mode, and importing a replacement keep their own discard questions", async () => {
  const sent: Command[] = [];
  let asked = 0;
  const io = {
    dispatch: async (command: Command): Promise<CommandResult> => {
      sent.push(command);
      return command.type === "Tsumego" ? { type: "TsumegoNeedsDiscardConfirmation", problem: ASKED, mode: "Frame" } : { type: "Done" };
    },
    confirmLeave: async () => {
      asked++;
      return true;
    },
    replacedBy: () => null,
  };
  assert.equal((await dispatchLeavingTsumego(ACTIONS[1][1], 1, io)).type, "Done");
  const back: Command = { type: "Tsumego", op: { op: "Exit", discard: null } };
  assert.equal((await dispatchLeavingTsumego(back, 1, io)).type, "TsumegoNeedsDiscardConfirmation");
  // Switching to 局部研究 asks its own question and never leaves the session.
  const study: Command = { type: "Tsumego", op: { op: "SwitchMode", mode: "LocalStudy", discard: null } };
  assert.equal((await dispatchLeavingTsumego(study, 1, io)).type, "TsumegoNeedsDiscardConfirmation");
  const importProblem: Command = { type: "Tsumego", op: {
    op: "ImportProblem", problem: { direction: 1, width: 2, height: 2, stones: [1, 0, 0, 0] }, discard: null, version: "7", skip: true,
  } };
  assert.equal((await dispatchLeavingTsumego(importProblem, 1, io)).type, "TsumegoNeedsDiscardConfirmation");
  assert.equal(asked, 0);
  assert.deepEqual(sent, [ACTIONS[1][1], back, study, importProblem]);
});

// The bar's own words (tsumego/text.ts) and the Java words it names the frame options with.
test("a shrinking frame list keeps the surviving variation and clears even a clamped cursor", () => {
  const a = { x: 17, y: 1 }, b = { x: 18, y: 1 };
  const original = { candidates: [{ point: a, pv: [a, b] }, { point: b, pv: [b] }] } as NodeAnalysisView;
  const update = { candidates: [{ point: a, pv: [a, { x: 17, y: 0 }] }] } as NodeAnalysisView;
  const held = frozenFrameMoves(original, update)!;
  assert.deepEqual(held.candidates[0].pv, [a, b]);
  assert.equal(held.candidates[1], undefined);
  const empty = frozenFrameMoves(held, { ...update, candidates: [], ko_threats: ["D1"] })!;
  assert.equal(empty.candidates[0], undefined);
  assert.deepEqual(frozenFrameMoves(empty, update)?.candidates[0].pv, update.candidates[0].pv);
  // The same point with no current PV must not revive the frozen continuation.
  const noVariation = { ...update, candidates: [{ ...update.candidates[0], pv: [] }] };
  assert.deepEqual(frozenFrameMoves(held, noVariation)?.candidates[0].pv, []);
});

test("an unframed proof exposes its own first point, but not during a retarget or after the position changes", () => {
  const first = { x: 1, y: 0 };
  const target: NonNullable<TsumegoSessionView["target"]> = {
    version: "first-position", status: "Ready", picking: null, color: "White",
    from: { x: 0, y: 0 }, to: { x: 1, y: 1 }, to_play: "Black",
    anchors: [{ x: 0, y: 0 }], stones: [{ x: 0, y: 0 }], liberties: [first, { x: 0, y: 1 }],
    black_threats: 0, white_threats: 0,
    proof: { first, branch: null, task: "1", used: 10, limit: 100, status: "Dead", snapback: false, threat_first: false },
  };
  assert.deepEqual(proofFirst(session({ target })), first);
  assert.equal(proofFirst(session({ target: { ...target, picking: "Replace" } })), null);
  assert.equal(proofFirst(session({ target: { ...target, version: "next-position", proof: null } })), null);
  assert.equal(proofFirst(session({ mode: "LocalStudy", target })), null);
});

test("the chosen reference turn overrides the recorded setup turn only while editing a problem", () => {
  const editing = session();
  const target: NonNullable<TsumegoSessionView["target"]> = {
    version: "white-to-play", status: "Ready", picking: null, color: "Black",
    from: { x: 0, y: 0 }, to: { x: 1, y: 1 }, to_play: "White",
    anchors: [{ x: 0, y: 0 }], stones: [{ x: 0, y: 0 }], liberties: [{ x: 0, y: 1 }],
    black_threats: 0, white_threats: 0, proof: null,
  };
  assert.equal(analysisSide({ ...editing, target }, editing.problem_to_play), "White");
  assert.equal(analysisSide({ ...ANALYZING, target }, "Black"), "Black");
});

const PRODUCT_KEYS = [
  "tsumegoMainEngine", "tsumegoSubEngine", "tsumegoNoLocal", "tsumegoOutsideKo",
  "tsumegoProofSource",
  "tsumegoAsk", "tsumegoSource", "tsumegoOffline", "tsumegoError", "tsumegoWaiting", "tsumegoTry",
  "tsumegoBar", "tsumegoPin", "tsumegoHide", "tsumegoDock", "tsumegoDetach", "tsumegoPhaseEdit", "tsumegoPhaseAnalyze", "tsumegoStartAnalysisTip", "tsumegoAutoBlack", "tsumegoAutoWhite",
  "tsumegoFrameKomi", "tsumegoBoxOnly", "tsumegoBoxOnlyTip", "tsumegoPreview", "tsumegoPreviewTip", "tsumegoParameters",
  "tsumegoTargetLabel", "tsumegoTargetNone", "tsumegoTargetSummary", "tsumegoTargetBlack", "tsumegoTargetWhite",
  "tsumegoTargetLiberties", "tsumegoTargetBlackTurn", "tsumegoTargetWhiteTurn", "tsumegoTargetLive", "tsumegoTargetKill",
  "tsumegoTargetMultiple", "tsumegoTargetSelect", "tsumegoTargetReplace", "tsumegoTargetAdd", "tsumegoTargetCancel", "tsumegoTargetClear",
  "tsumegoTargetPickReplace", "tsumegoTargetPickAdd", "tsumegoTargetChanged", "tsumegoTargetOutside", "tsumegoTargetCaptured",
  "tsumegoOriginalTrial", "tsumegoProofStart", "tsumegoProofStop", "tsumegoProofTry", "tsumegoProofRestart",
  "tsumegoProofDeepen", "tsumegoProofContinue", "tsumegoProofLimit", "tsumegoProofNextLimit",
  "tsumegoProofConditions", "tsumegoProofProgress", "tsumegoProofUnverified", "tsumegoProofRunning", "tsumegoProofAlive", "tsumegoProofDead",
  "tsumegoProofSeki", "tsumegoProofSnapback", "tsumegoProofThreatFirst", "tsumegoProofAdvanced",
  "tsumegoProofThreatBlack", "tsumegoProofThreatWhite", "tsumegoProofThreatHint", "tsumegoProofThreatRange", "tsumegoProofThreatCounts",
  "tsumegoProofNodes", "tsumegoProofDepth", "tsumegoProofBoundary", "tsumegoProofHistory", "tsumegoProofRules",
  "tsumegoProofUnsettled", "tsumegoProofStopped", "tsumegoProofFailed",
  "tsumegoClearProblem", "tsumegoPosition", "tsumegoTopLeft", "tsumegoTopRight", "tsumegoBottomLeft", "tsumegoBottomRight",
  "tsumegoCenter", "tsumegoShiftLeft", "tsumegoShiftRight", "tsumegoShiftUp", "tsumegoShiftDown", "tsumegoBack", "tsumegoKeep",
  "tsumegoSaveAs", "tsumegoExportProblem", "tsumegoExportProblemTip", "tsumegoProblemFile", "tsumegoEmptyProblem",
  "tsumegoAllEdgesTouched", "tsumegoWallDistanceRange", "tsumegoBoardTooSmall", "tsumegoNoRoomBlack", "tsumegoNoRoomWhite",
  "tsumegoVariationsReset", "tsumegoDiscardOnBack", "tsumegoDiscardAndBack", "tsumegoDiscardOnLeave",
  "tsumegoDiscardAndContinue", "tsumegoStay", "tsumegoProblemToPlay", "tsumegoDiscardOnCapture", "tsumegoDiscardAndCapture",
  // 局部研究
  "tsumegoMode", "tsumegoModeFrame", "tsumegoModeStudy", "tsumegoStudyHint", "tsumegoStudyNeedsRegion", "tsumegoStudyRestarted",
  "tsumegoRegionTool", "tsumegoRegionToolTip", "tsumegoUndoRegion", "tsumegoClearRegions", "tsumegoDepth", "tsumegoDepthTip",
  "tsumegoDepthCustom", "tsumegoDepthRange", "tsumegoKomi", "tsumegoKomiRange", "tsumegoBalanceKomi", "tsumegoBalanceKomiTip",
  "tsumegoRebalance", "tsumegoBalancing", "tsumegoCancelBalance", "tsumegoResetKomi", "tsumegoBalancedKomi",
  "tsumegoBalanceNoEngine", "tsumegoBalanceNotKataGo", "tsumegoStartToPlay", "tsumegoStartToPlayTip", "tsumegoIsolate",
  "tsumegoIsolateTip", "tsumegoDiscardOnStudy", "tsumegoDiscardAndStudy", "tsumegoDiscardOnLeaveInStudy",
  "tsumegoDiscardOnCaptureInStudy", "tsumegoActionUnavailable",
];
const JAVA_KEYS = [
  "TsumeGoFrame.lblToPlay", "TsumeGoFrame.rdoKeepOn", "TsumeGoFrame.rdoBlackToPlay", "TsumeGoFrame.rdoWhiteToPlay",
  "TsumeGoFrame.lblAttacker", "TsumeGoFrame.rdoAutoDetect", "TsumeGoFrame.rdoBlackAttack", "TsumeGoFrame.rdoWhiteAttack",
  "TsumeGoFrame.lblKoThreat", "TsumeGoFrame.rdoKoBoth", "TsumeGoFrame.rdoKoAttacker", "TsumeGoFrame.rdoKoDefender",
  "TsumeGoFrame.rdoKoNone", "TsumeGoFrame.lblWallDistance", "TsumeGoFrame.btnCapture",
];

test("every word of the 死活分析 panel is written in all six languages, with the same placeholders", () => {
  const placeholders = (text: string) => [...text.matchAll(/\{\d+\}/g)].map((m) => m[0]).sort().join();
  for (const key of PRODUCT_KEYS) {
    const chinese = productIn("ZhCn", key);
    for (const language of LANGUAGES) {
      const text = productIn(language, key);
      assert.ok(text && text !== key, `${key} in ${language}`);
      assert.equal(placeholders(text), placeholders(chinese), `${key} placeholders in ${language}`);
    }
    // Each language has its own text, not another's left behind.
    assert.notEqual(productIn("EnUs", key), productIn("ZhCn", key), `${key} in English`);
  }
  for (const key of JAVA_KEYS) for (const language of LANGUAGES) assert.notEqual(tIn(language, key), key, `${key} in ${language}`);
  // 分析 > 局部研究 and its function search words, each language from its own table (tIn would
  // fall back to another language's text).
  const own = productStrings.strings as Record<string, Record<string, string>>;
  for (const key of ["Menu.localStudy", "FunctionSearch.aliases.game.local-study", "FunctionSearch.description.game.local-study"]) {
    for (const language of LANGUAGES) assert.ok(own[language]?.[key], `${key} in ${language}`);
    assert.notEqual(own.EnUs[key], own.ZhCn[key], `${key} in English`);
  }
});

test("proof readouts show actual node counts, each offered budget, and threat quotas without losing try coordinates", () => {
  for (const language of LANGUAGES) {
    const progress = productIn(language, "tsumegoProofProgress", 1_234, 10_000);
    assert.match(progress, /1,234/, language);
    assert.match(progress, /10,000/, language);
    assert.equal(productIn(language, "tsumegoProofLimitValue", 10_000), "10,000", language);
    assert.equal(productIn(language, "tsumegoProofLimitValue", 100_000), "100,000", language);
    assert.equal(productIn(language, "tsumegoProofLimitValue", 1_000_000), "1,000,000", language);
    assert.match(productIn(language, "tsumegoProofConditions", 32), /32/, language);
    assert.match(productIn(language, "tsumegoProofLimit", 10_000), /10,000/, language);
    assert.match(productIn(language, "tsumegoProofDeepen", 100_000), /100,000/, language);
    assert.match(productIn(language, "tsumegoProofContinue", 1_000_000), /1,000,000/, language);
    const threats = productIn(language, "tsumegoProofThreatCounts", 2, 7);
    assert.match(threats, /\b2\b/, language);
    assert.match(threats, /\b7\b/, language);
    assert.match(productIn(language, "tsumegoProofTry", "D17"), /\bD17\b/, language);
    assert.match(productIn(language, "tsumegoProofTrial", "C14"), /C14/, language);
    assert.match(productIn(language, "tsumegoProofExchange", "B8", 3), /B8.*3/, language);
  }
});

test("reference readouts keep the source name and trial coordinate in all six languages", () => {
  for (const language of LANGUAGES) {
    assert.match(productIn(language, "tsumegoSource", "KataGo Test"), /KataGo Test/, language);
    assert.match(productIn(language, "tsumegoTry", "C17"), /C17/, language);
  }
});

test("a question asked in 局部研究 does not send the user to 仅导出原题面, which only 死活围墙's panel has", () => {
  for (const [frame, study] of [
    ["tsumegoDiscardOnLeave", "tsumegoDiscardOnLeaveInStudy"],
    ["tsumegoDiscardOnCapture", "tsumegoDiscardOnCaptureInStudy"],
    ["tsumegoDiscardOnPicture", "tsumegoDiscardOnPictureInStudy"],
  ]) {
    for (const language of LANGUAGES) {
      const exportProblem = productIn(language, "tsumegoExportProblem");
      assert.ok(productIn(language, frame).includes(exportProblem), `${frame} in ${language}`);
      const text = productIn(language, study);
      assert.ok(text !== study && !text.includes(exportProblem), `${study} in ${language}`);
    }
  }
});

test("on a Gomoku record 死活题, 局部研究, 抓取死活题, 打开图片 and 粘贴图片识图 stay greyed with their reason in every language", () => {
  for (const id of ["game.tsumego", "game.local-study", "menu.captureTsumeGo", "menu.openTsumegoImage", "menu.pasteTsumegoImage"]) {
    assert.equal(unavailableReason(id, "Go"), null, id);
    const reason = unavailableReason(id, "Gomoku");
    assert.equal(reason?.key, "gomokuUnavailableTsumego", id);
    for (const language of LANGUAGES) assert.notEqual(productIn(language, reason!.key), reason!.key, `${id} in ${language}`);
  }
});
