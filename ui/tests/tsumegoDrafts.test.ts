// Numbers typed in the panel's own window: each is taken once, or dropped, or goes with its problem.
// The test plays that window over its channel (wire.ts) and the core behind the commands.
import assert from "node:assert/strict";
import { test } from "node:test";
import type { CommandResult, TsumegoCommand, TsumegoFrameSettings } from "../src/contract/generated.ts";
import { numberEdits, type ToolInput, type ToolSnapshot } from "../src/tsumego/wire.ts";
import { channel } from "./panelParts.ts";

// Not a static import: the module resolves only with the hooks of panelParts.ts in place.
const { bindTsumegoPanel, focusTsumegoPanel, refreshTsumegoPanel } = await import("../src/tsumego/panel.ts");
bindTsumegoPanel(() => {});

const settled = () => new Promise(setImmediate);
const FRAME: TsumegoFrameSettings = { attacker: "Auto", koThreat: "None", wallDistance: 2, allowBoxOnly: false };
/** The previous problem's. */
const OTHER: TsumegoFrameSettings = { attacker: "White", koThreat: "None", wallDistance: 5, allowBoxOnly: false };

/** A session whose first problem is open on its second page in the panel's own window. */
async function open() {
  let receive = (_event: { payload: unknown }) => {};
  let token = "";
  let shown!: ToolSnapshot;
  channel.listen = (event, listener) => {
    token = event.slice(event.indexOf(":") + 1);
    receive = listener;
  };
  channel.emit = (_event, data) => { shown = data as ToolSnapshot; };

  const sent: TsumegoCommand[] = [];
  let document = 10;
  let revision = 0;
  const problem = (turn: number) => ({ turn, frame: FRAME, black: 0, white: 0 });
  let now = problem(0);
  let other = { ...problem(1), frame: OTHER };
  let hold: Promise<void> | null = null;
  const view = () => {
    const tsumego = {
      mode: "Frame", phase: "Analyzing", turn: now.turn, analysis: "Stopped", nothing_to_offer: false, board_size: { width: 19, height: 19 },
      problem_to_play: "Black", problem_stone_count: 6, has_variations: false, origin_komi: 7.5, origin_has_moves: false, study: null, study_kept: false,
      wall_distance_min: 1, wall_distance_max: 16, frame: now.frame, applied: null, trail: { steps: [], shown: 0, hidden: 0 },
      target: {
        version: `${document}:${revision}`, picking: false, color: "White", status: "Ready", anchors: [{ x: 0, y: 0 }], stones: [{ x: 0, y: 0 }],
        black_threats: now.black, white_threats: now.white, proof: null,
      },
    };
    channel.state.view = {
      document: { id: document, revision }, position: { node: 0 }, engine: { foreground: null }, previous_problem: true,
      settings: { display: { coordinateStyle: "Normal" } }, tsumego,
    };
    refreshTsumegoPanel(tsumego as never);
  };
  channel.run = async ({ op }) => {
    if (!op) return { type: "Done" };
    sent.push(op);
    const waits = hold;
    const at = now;
    if (op.op === "SetProofThreats") Object.assign(at, { black: op.black, white: op.white }), revision++;
    if (op.op === "SetFrameSettings") at.frame = op.settings;
    if (op.op === "PreviousProblem") {
      [now, other] = [{ ...other, turn: now.turn + 1 }, now];
      document++;
    }
    if (waits) await waits;
    view();
    return { type: "Done" } satisfies CommandResult;
  };

  refreshTsumegoPanel(null);
  view();
  await settled();
  receive({ payload: { kind: "ready", token } });
  await settled();
  const act = async (action: Partial<Extract<ToolInput, { kind: "action" }>>) => {
    receive({ payload: { kind: "action", token, version: shown.version, ...action } });
    await settled();
  };
  const w = {
    sent, act,
    snapshot: () => shown,
    /** What the window's fields show. */
    value: (key: string) => shown.values[key],
    type: (key: string, value: string) => act({ key, event: "draft", value }),
    enter: (key: string, value: string) => act({ key, event: "change", value }),
    /** A press while `field`, holding `value`, has the keyboard: the window sends both. */
    press: (key: string, field?: string, value?: string) => act({ key, event: "click", field, value }),
    async minimizeAndRestore() {
      receive({ payload: { kind: "minimized", token } });
      await settled();
      focusTsumegoPanel();
      await settled();
    },
    /** The answers and views of what is sent from here on wait for the returned call. */
    hold() {
      const { promise, resolve } = Promise.withResolvers<void>();
      hold = promise;
      return async () => {
        hold = null;
        resolve();
        await settled();
      };
    },
    previous: async (field?: string, value?: string) => {
      await w.press("tsumego.menu.problem", field, value);
      await w.press("tsumego.menu.problem.previous");
    },
    frame: () => now.frame,
    threats: () => [now.black, now.white],
    count: (op: TsumegoCommand["op"]) => sent.filter((c) => c.op === op).length,
  };
  await w.press("tsumego.more");
  return w;
}

const WALL = "tsumego.wall";
const BLACK = "tsumego.proof.blackThreats";

test("Enter and Tab submit two wall distances even if a ko change finishes during the second edit", async () => {
  const w = await open();
  const field = document.createElement("input");
  field.dataset.key = WALL;
  const edits = numberEdits(() => true, (_, event, value, edit) => void w.act({ key: WALL, event, value, edit }));
  edits.bind(field);
  let version = w.snapshot().version;
  const refresh = () => {
    const snap = w.snapshot();
    edits.show(field, snap, version !== snap.version);
    version = snap.version;
  };
  refresh();
  const type = async (value: string) => {
    field.value = value;
    field.dispatchEvent(new Event("input"));
    await settled();
    refresh();
  };
  await type("5");
  field.dispatchEvent(Object.assign(new Event("keydown"), { key: "Enter" }));
  await settled();
  assert.equal(w.frame().wallDistance, 5);
  refresh();
  const answer = w.hold();
  await w.enter(BLACK, "1");
  await type("2");
  await answer();
  refresh();
  assert.equal(w.frame().wallDistance, 5);
  field.dispatchEvent(new Event("blur"));
  await settled();
  assert.equal(w.frame().wallDistance, 2);
  await w.minimizeAndRestore();
  assert.equal(w.value(WALL), "2");
  assert.equal(w.count("SetFrameSettings"), 2);
});

test("a ko-threat allowance taken by leaving the page stays after the panel was minimized", async () => {
  const w = await open();
  await w.type(BLACK, "2");
  await w.press("tsumego.toTrail", BLACK, "2");
  assert.deepEqual(w.threats(), [2, 0]);
  await w.minimizeAndRestore();
  assert.deepEqual(w.threats(), [2, 0]);
  assert.equal(w.count("SetProofThreats"), 1);
  await w.press("tsumego.more");
  assert.equal(w.value(BLACK), "2");
});

test("and so it does when a button of the verification took it", async () => {
  const w = await open();
  await w.type(BLACK, "2");
  await w.press("tsumego.proof.action", BLACK, "2");
  await w.press("tsumego.toTrail");
  await w.minimizeAndRestore();
  assert.deepEqual(w.threats(), [2, 0]);
  assert.equal(w.count("SetProofThreats"), 1);
});

test("a number not entered goes with the minimized panel, taking nothing", async () => {
  const w = await open();
  await w.type(BLACK, "2");
  await w.type(WALL, "3");
  await w.minimizeAndRestore();
  assert.deepEqual([w.value(BLACK), w.value(WALL)], ["0", "2"]);
  await w.press("tsumego.toTrail");
  assert.deepEqual(w.sent, []);
});

for (const [name, text] of [["typed", "3"], ["that is none", "x"]]) {
  test(`a wall distance ${name} stays out of the problem that takes the place of its own`, async () => {
    const w = await open();
    await w.type(WALL, text);
    await w.previous(WALL, text);
    await w.press("tsumego.more");
    assert.equal(w.value(WALL), "5");
    await w.press("tsumego.ko.Both");
    assert.deepEqual(w.frame(), { ...OTHER, koThreat: "Both" });
    await w.previous();
    await w.press("tsumego.more");
    assert.equal(w.value(WALL), "2");
    await w.press("tsumego.ko.Attacker");
    assert.deepEqual(w.frame(), { ...FRAME, koThreat: "Attacker" });
  });
}

test("nor do the options still being answered reach it", async () => {
  const w = await open();
  const answer = w.hold();
  await w.enter(WALL, "3");
  await w.press("tsumego.attacker.Black");
  await w.previous();
  await answer();
  await w.press("tsumego.more");
  assert.equal(w.value(WALL), "5");
  await w.press("tsumego.ko.Both");
  assert.deepEqual(w.frame(), { ...OTHER, koThreat: "Both" });
});

test("a distance typed goes with an option, and is taken for good", async () => {
  const w = await open();
  await w.type(WALL, "3");
  await w.press("tsumego.ko.Both", WALL, "3");
  assert.deepEqual(w.frame(), { ...FRAME, koThreat: "Both", wallDistance: 3 });
  await w.minimizeAndRestore();
  assert.equal(w.value(WALL), "3");
  assert.equal(w.count("SetFrameSettings"), 1);
});
