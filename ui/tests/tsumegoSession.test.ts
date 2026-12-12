// 死活分析 in the interface: what the bar and the board show of the core's session view
// (ui/src/tsumego/model.ts), leaving a session with unsaved 原题面 for another action
// (ui/src/tsumego/exitGuard.ts), the bar's words in every language and 死活题's 棋类 judgement.
// Run with `npm test`.
import assert from "node:assert/strict";
import { test } from "node:test";
import type { Command, CommandResult, TsumegoPreviewView, TsumegoSessionView } from "../src/contract/generated.ts";
import { unavailableReason } from "../src/availability/table.ts";
import { productIn, tIn } from "../src/i18n/index.ts";
import { autoAttacker, enterRefusal, frameGhost, frameKomi, sessionNotes } from "../src/tsumego/model.ts";
import { dispatchLeavingTsumego } from "../src/tsumego/exitGuard.ts";
import "../src/availability/text.ts";
import "../src/tsumego/text.ts";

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

test("死活题 on a position the frame cannot take as a whole says so in every language instead of doing nothing", () => {
  const allEdges = enterRefusal({ kind: "AllEdgesTouched", attacker: "Black" });
  const tooSmall = enterRefusal({ kind: "BoardTooSmall", min: 1, max: 0 });
  assert.deepEqual(allEdges, { key: "tsumegoEnterAllEdges", args: [] });
  assert.deepEqual(tooSmall, { key: "tsumegoBoardTooSmall", args: [] });
  assert.equal(enterRefusal({ kind: "EditingEmpty" }), null);
  assert.equal(enterRefusal({ kind: "EditingLocal" }), null);
  for (const language of LANGUAGES) {
    for (const message of [allEdges!, tooSmall!]) assert.notEqual(productIn(language, message.key), message.key, `${message.key} in ${language}`);
  }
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
 *  an exit answered for that problem restores RESTORED_DOC, and the action then runs. `edited`
 *  changes the problem while the user is being asked (the question was open in another window).
 *  Records what was sent and whether the user was asked. */
function core(answer: boolean, edited = false) {
  const sent: [Command, number | null][] = [];
  let asked = 0;
  let exited = false;
  let problem = ASKED;
  const io = {
    dispatch: async (command: Command, record: number | null): Promise<CommandResult> => {
      sent.push([command, record]);
      if (command.type === "Tsumego" && command.op.op === "Exit") {
        const discard = command.op.discard;
        if (discard?.session !== problem.session || discard.revision !== problem.revision) return { type: "TsumegoNeedsDiscardConfirmation", problem };
        exited = true;
        return { type: "Done" };
      }
      return exited ? { type: "Done" } : { type: "TsumegoNeedsDiscardConfirmation", problem };
    },
    confirmLeave: async () => {
      asked++;
      if (edited) problem = { ...problem, revision: problem.revision + 1 };
      return answer;
    },
    replacedBy: () => (exited ? RESTORED_DOC : null),
  };
  return { io, sent, asked: () => asked, exited: () => exited };
}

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

test("nothing is asked when the core does not ask, and 返回原谱 asks in its own words", async () => {
  const sent: Command[] = [];
  let asked = 0;
  const io = {
    dispatch: async (command: Command): Promise<CommandResult> => {
      sent.push(command);
      return command.type === "Tsumego" ? { type: "TsumegoNeedsDiscardConfirmation", problem: ASKED } : { type: "Done" };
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
  assert.equal(asked, 0);
  assert.deepEqual(sent, [ACTIONS[1][1], back]);
});

// The bar's own words (tsumego/text.ts) and the Java words it names the frame options with.
const PRODUCT_KEYS = [
  "tsumegoBar", "tsumegoPhaseEdit", "tsumegoPhaseAnalyze", "tsumegoStartAnalysisTip", "tsumegoAutoBlack", "tsumegoAutoWhite",
  "tsumegoFrameKomi", "tsumegoBoxOnly", "tsumegoBoxOnlyTip", "tsumegoPreview", "tsumegoPreviewTip", "tsumegoParameters",
  "tsumegoClearProblem", "tsumegoPosition", "tsumegoTopLeft", "tsumegoTopRight", "tsumegoBottomLeft", "tsumegoBottomRight",
  "tsumegoCenter", "tsumegoShiftLeft", "tsumegoShiftRight", "tsumegoShiftUp", "tsumegoShiftDown", "tsumegoBack", "tsumegoKeep",
  "tsumegoSaveAs", "tsumegoExportProblem", "tsumegoExportProblemTip", "tsumegoProblemFile", "tsumegoEmptyProblem",
  "tsumegoAllEdgesTouched", "tsumegoWallDistanceRange", "tsumegoBoardTooSmall", "tsumegoNoRoomBlack", "tsumegoNoRoomWhite",
  "tsumegoVariationsReset", "tsumegoEnterAllEdges", "tsumegoDiscardOnBack", "tsumegoDiscardAndBack", "tsumegoDiscardOnLeave",
  "tsumegoDiscardAndContinue", "tsumegoStay", "tsumegoProblemToPlay", "tsumegoDiscardOnCapture", "tsumegoDiscardAndCapture",
];
const JAVA_KEYS = [
  "TsumeGoFrame.lblToPlay", "TsumeGoFrame.rdoKeepOn", "TsumeGoFrame.rdoBlackToPlay", "TsumeGoFrame.rdoWhiteToPlay",
  "TsumeGoFrame.lblAttacker", "TsumeGoFrame.rdoAutoDetect", "TsumeGoFrame.rdoBlackAttack", "TsumeGoFrame.rdoWhiteAttack",
  "TsumeGoFrame.lblKoThreat", "TsumeGoFrame.rdoKoBoth", "TsumeGoFrame.rdoKoAttacker", "TsumeGoFrame.rdoKoDefender",
  "TsumeGoFrame.rdoKoNone", "TsumeGoFrame.lblWallDistance", "TsumeGoFrame.btnCapture",
];

test("every word of the 死活分析 bar is written in all six languages, with the same placeholders", () => {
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
});

test("on a Gomoku record 死活题 and 抓取死活题 stay greyed with their reason in every language", () => {
  for (const id of ["game.tsumego", "menu.captureTsumeGo"]) {
    assert.equal(unavailableReason(id, "Go"), null, id);
    const reason = unavailableReason(id, "Gomoku");
    assert.equal(reason?.key, "gomokuUnavailableTsumego", id);
    for (const language of LANGUAGES) assert.notEqual(productIn(language, reason!.key), reason!.key, `${id} in ${language}`);
  }
});
