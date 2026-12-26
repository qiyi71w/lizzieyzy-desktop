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
async function open(walled = false, study = false, analysis = "Stopped") {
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
  let shownDocument = document;
  let revision = 0;
  let node = 0;
  const problem = (turn: number) => ({ turn, frame: FRAME, black: 0, white: 0 });
  let now = problem(0);
  let other = { ...problem(1), frame: OTHER };
  let hold: Promise<void> | null = null;
  let seq = 0;
  let komi = 6.5;
  let depth = 8;
  let held = false;
  channel.numberView = undefined;
  let showFirst = false;
  const view = () => {
    const tsumego = {
      mode: study ? "LocalStudy" : "Frame", phase: "Analyzing", turn: now.turn, analysis, nothing_to_offer: false, board_size: { width: 19, height: 19 },
      problem_to_play: "Black", problem_stone_count: 6, has_variations: false, origin_komi: 6.5, origin_has_moves: false, study_kept: false,
      study: study ? { regions: [], depth, to_play: "Black", origin_to_play: "Black", komi, komi_locked: komi !== 6.5,
        balancing: false, balance_unavailable: null, secondary_unrestricted: false } : null,
      wall_distance_min: 1, wall_distance_max: 16, frame: now.frame, trail: { steps: [], shown: 0, hidden: 0 },
      applied: walled ? { attacker: "Black", to_play: "Black", komi: 0, no_room: [], allow_box_only: false, problem_points: [], ko_threat_points: [] } : null,
      target: {
        version: `${document}:${revision}`, picking: false, color: "White", status: "Ready", anchors: [{ x: 0, y: 0 }], stones: [{ x: 0, y: 0 }],
        black_threats: now.black, white_threats: now.white, proof: null,
      },
    };
    shownDocument = document;
    channel.state.view = {
      seq: ++seq,
      document: { id: document, revision }, position: { node }, engine: { foreground: null }, previous_problem: true,
      settings: { display: { coordinateStyle: "Normal" } }, tsumego,
    };
    refreshTsumegoPanel(tsumego as never);
  };
  let holdView = false;
  channel.run = async ({ op }) => {
    if (!op) return { type: "Done" };
    // The desktop rejects tool commands captured for a document that has already been replaced.
    if (walled && shownDocument !== document) return null;
    sent.push(op);
    channel.numberView = undefined;
    if (op.op === "SetStudyDepth") depth = op.depth;
    if (op.op === "ResetStudyKomi") komi = 6.5;
    if (op.op === "SetStudyKomi") {
      if (op.komi === 13) return { type: "Unchanged" };
      komi = op.komi;
    }
    const waits = hold;
    const at = now;
    if (op.op === "SetProofThreats") Object.assign(at, { black: op.black, white: op.white }), revision++;
    if (op.op === "SetFrameSettings") {
      at.frame = op.settings;
      if (walled) document++; // An applied wall replays the move tree into a fresh document.
    }
    if (op.op === "PreviousProblem") {
      [now, other] = [{ ...other, turn: now.turn + 1 }, now];
      document++;
    }
    if (waits) {
      if (showFirst) view();
      await waits;
    }
    channel.numberView = seq + 1;
    if (held) return { type: "Done" };
    if (holdView) {
      channel.replacement = document;
      setImmediate(() => {
        channel.replacement = null;
        holdView = false;
        view();
      });
    } else view();
    return { type: "Done" } satisfies CommandResult;
  };

  refreshTsumegoPanel(null);
  view();
  await settled();
  receive({ payload: { kind: "ready", token } });
  await settled();
  let serial = 0;
  const typed = new Map<string, number>();
  const act = async (action: Partial<Extract<ToolInput, { kind: "action" }>>) => {
    receive({ payload: { kind: "action", token, version: shown.version, editEpoch: shown.editEpoch, ...action } });
    await settled();
  };
  const w = {
    sent, act,
    async move() { node++; view(); await settled(); },
    snapshot: () => shown,
    /** What the window's fields show. */
    value: (key: string) => shown.values[key],
    type: (key: string, value: string) => {
      typed.set(key, ++serial);
      return act({ key, event: "draft", value, edit: serial });
    },
    enter: (key: string, value: string) => act({ key, event: "change", value, edit: ++serial }),
    /** A press while `field`, holding `value`, has the keyboard: the window sends both. */
    press: (key: string, field?: string, value?: string) => act({ key, event: "click", field, value,
      edit: field ? typed.get(field) : undefined, press: field ? ++serial : undefined }),
    async minimizeAndRestore(whileHidden?: () => Promise<void>) {
      receive({ payload: { kind: "minimized", token } });
      await settled();
      await whileHidden?.();
      focusTsumegoPanel();
      await settled();
    },
    delayView() { holdView = true; },
    pauseViews() { held = true; },
    async resumeViews(skip = false) { held = false; if (skip) seq++; view(); await settled(); },
    async modal() { channel.dialog = true; view(); channel.dialog = false; view(); await settled(); },
    komi: () => komi,
    depth: () => depth,
    /** The answers and views of what is sent from here on wait for the returned call. */
    hold(publishFirst = false) {
      showFirst = publishFirst;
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
  if (!study) await w.press("tsumego.more");
  return w;
}

const WALL = "tsumego.wall";
const BLACK = "tsumego.proof.blackThreats";

async function wallEditor(holdEnter = false, showFirst = false) {
  const w = await open(holdEnter);
  let field = document.createElement("input");
  field.dataset.key = WALL;
  const queued: Parameters<typeof w.act>[0][] = [];
  let delay = false;
  const edits = numberEdits(() => true, (_, event, value, edit) => {
    const msg = { key: WALL, event, value, edit, version, editEpoch };
    if (delay) queued.push(msg);
    else void w.act(msg);
  });
  edits.bind(field);
  let version = w.snapshot().version;
  let editEpoch = w.snapshot().editEpoch;
  const refresh = () => {
    const snap = w.snapshot();
    version = snap.version;
    editEpoch = snap.editEpoch;
    edits.show(field, snap);
  };
  refresh();
  const type = async (value: string) => {
    field.value = value;
    field.dispatchEvent(new Event("input"));
    await settled();
    refresh();
  };
  await type("5");
  const answer = holdEnter ? w.hold(showFirst) : null;
  field.dispatchEvent(Object.assign(new Event("keydown"), { key: "Enter" }));
  await settled();
  assert.equal(w.frame().wallDistance, 5);
  refresh();
  return {
    w, type, refresh, answer, value: () => field.value,
    press: (key: string) => w.act({ event: "click", key, version, editEpoch, ...edits.press(field) }),
    holdPress(key: string) {
      const msg = { event: "click", key, version, editEpoch, ...edits.press(field) } as const;
      return () => w.act(msg);
    },
    delay() { delay = true; },
    async deliver(newestFirst = false) {
      delay = false;
      if (newestFirst) queued.reverse();
      for (const msg of queued.splice(0)) {
        await w.act(msg);
        refresh();
      }
    },
    rebuild() {
      field = document.createElement("input");
      field.dataset.key = WALL;
      edits.bind(field);
      refresh();
    },
    async tab() {
      field.dispatchEvent(new Event("blur"));
      await settled();
    },
  };
}

test("the reply to Enter rebuilds the wall at the same node while the next distance is being typed", async () => {
  const ed = await wallEditor(true);
  await ed.type("3");
  await ed.answer!();
  ed.refresh();
  assert.equal(ed.value(), "3");
  assert.equal(ed.w.frame().wallDistance, 5);
  await ed.tab();
  ed.refresh();
  assert.deepEqual([ed.value(), ed.w.value(WALL), ed.w.frame().wallDistance], ["3", "3", 3]);
  assert.deepEqual(ed.w.sent, [5, 3].map(wallDistance => ({ op: "SetFrameSettings", settings: { ...FRAME, wallDistance } })));
});

test("a step takes the typed distance even when it beats the draft to the main window", async () => {
  const ed = await wallEditor();
  ed.delay();
  await ed.type("3");
  await ed.press(`${WALL}.up`);
  ed.refresh();
  assert.equal(ed.w.frame().wallDistance, 4);
  await ed.deliver();
  ed.refresh();
  await ed.tab();
  ed.refresh();
  assert.deepEqual([ed.value(), ed.w.value(WALL), ed.w.frame().wallDistance], ["4", "4", 4]);
  assert.deepEqual(ed.w.sent, [5, 4].map(wallDistance => ({ op: "SetFrameSettings", settings: { ...FRAME, wallDistance } })));
});

test("Tab before the Enter reply targets the replacement frame without losing the next edit", async () => {
  const ed = await wallEditor(true);
  await ed.type("3");
  await ed.tab();
  await ed.answer!();
  ed.refresh();
  assert.deepEqual([ed.value(), ed.w.frame().wallDistance, ed.w.count("SetFrameSettings")], ["3", 3, 2]);
});

test("an option takes an in-flight wall edit without a second change on blur", async () => {
  const ed = await wallEditor();
  ed.delay();
  await ed.type("3");
  await ed.press("tsumego.ko.Both");
  ed.refresh();
  await ed.deliver();
  await ed.tab();
  assert.deepEqual(ed.w.frame(), { ...FRAME, koThreat: "Both", wallDistance: 3 });
  assert.equal(ed.w.count("SetFrameSettings"), 2);
});

for (const delayed of [false, true]) {
  test(`a step takes 3 even if the next draft arrives ${delayed ? "before" : "after"} it`, async () => {
    const ed = await wallEditor();
    await ed.type("3");
    const step = ed.holdPress(`${WALL}.up`);
    if (!delayed) await step();
    await ed.type("7");
    if (delayed) await step();
    ed.refresh();
    assert.equal(ed.value(), "7");
    await ed.w.minimizeAndRestore();
    ed.refresh();
    assert.deepEqual([ed.value(), ed.w.frame().wallDistance], ["4", 4]);
    assert.deepEqual(ed.w.sent, [5, 4].map(wallDistance => ({ op: "SetFrameSettings", settings: { ...FRAME, wallDistance } })));
  });
}

for (const tab of [true, false]) {
  test(`return to the trail before the answer ${tab ? "keeps the Tab confirmation" : "discards the draft"}`, async () => {
    const ed = await wallEditor(true, true);
    await ed.type("3");
    if (tab) await ed.tab();
    await ed.w.press("tsumego.toTrail");
    await ed.answer!();
    await ed.w.press("tsumego.more");
    ed.refresh();
    const distance = tab ? 3 : 5;
    assert.deepEqual([ed.value(), ed.w.frame().wallDistance], [String(distance), distance]);
    assert.equal(ed.w.count("SetFrameSettings"), tab ? 2 : 1);
  });
}

for (const first of ["page", "Tab"]) {
  for (const answer of ["visible", "minimized", "restored"]) {
    test(`${first} first fixes the wall distance even when the answer arrives ${answer}`, async () => {
      const ed = await wallEditor(true, true);
      if (first === "page") await ed.press("tsumego.toTrail");
      await ed.type("3");
      await ed.tab();
      if (first === "Tab") await ed.w.press("tsumego.toTrail");
      if (answer !== "visible") await ed.w.minimizeAndRestore(answer === "minimized" ? ed.answer! : undefined);
      if (answer !== "minimized") await ed.answer!();
      const trail = ed.w.snapshot().editEpoch;
      await ed.w.press("tsumego.more");
      ed.refresh();
      const expected = first === "page" ? 5 : 3;
      const writes = ed.w.sent.flatMap(c => c.op === "SetFrameSettings" ? [c.settings.wallDistance] : []);
      assert.deepEqual([ed.value(), ed.w.frame().wallDistance, writes],
        [String(expected), expected, first === "page" ? [5] : [5, 3]]);
      assert.notEqual(ed.w.snapshot().editEpoch, trail, "the wall page reopened from the trail");
    });
  }
}

test("a turn waits through a preceding confirmation that temporarily locks the focused field", async () => {
  const ed = await wallEditor(true, true);
  await ed.w.enter(BLACK, "2");
  await ed.w.press("tsumego.toTrail", BLACK);
  await ed.answer!();
  await ed.w.enter(WALL, "6");
  assert.deepEqual(ed.w.threats(), [2, 0]);
  assert.equal(ed.w.frame().wallDistance, 5);
});

test("leaving the trail seals its verification fields until the new page is shown", async () => {
  const w = await open(false, false, "NoEngine");
  await w.press("tsumego.toTrail");
  w.pauseViews();
  await w.enter(BLACK, "2");
  await w.press("tsumego.more");
  await w.minimizeAndRestore();
  await w.enter(BLACK, "3");
  await w.resumeViews();
  assert.deepEqual(w.threats(), [2, 0]);
  await w.enter(WALL, "4");
  await w.enter(BLACK, "1");
  assert.equal(w.frame().wallDistance, 4);
  assert.deepEqual(w.threats(), [1, 0]);
});

test("a hidden, stale or invalid page press leaves the current page editable", async () => {
  const ed = await wallEditor(true, true);
  const key = "tsumego.toTrail";
  await ed.w.press("tsumego.more");
  await ed.w.act({ event: "click", key, version: ed.w.snapshot().version - 1 });
  await ed.w.press(key, "tsumego.studyKomiField");
  await ed.w.act({ event: "click", key, field: WALL, press: 1 });
  const button = document.getElementById("bottombar")!.parentElement!.querySelector<HTMLButtonElement>(`button[data-key="${key}"]`)!;
  button.disabled = true;
  try {
    await ed.w.press(key);
  } finally {
    button.disabled = false;
  }
  await ed.type("3");
  await ed.tab();
  await ed.answer!();
  assert.equal(ed.w.frame().wallDistance, 3);
});

for (const change of ["move", "modal"] as const) {
  test(`a ${change} cancels a waiting turn and lets the current page accept input`, async () => {
    const ed = await wallEditor(true, true);
    await ed.press("tsumego.toTrail");
    await ed.w[change]();
    await ed.answer!();
    await ed.w.enter(WALL, "4");
    assert.equal(ed.w.frame().wallDistance, 4);
  });
}

test("a page press keeps the allowance it took, not text typed after restore", async () => {
  const ed = await wallEditor(true, true);
  await ed.w.type(BLACK, "2");
  await ed.w.press("tsumego.toTrail", BLACK, "2");
  await ed.w.minimizeAndRestore();
  await ed.w.enter(BLACK, "3");
  await ed.answer!();
  assert.deepEqual(ed.w.threats(), [2, 0]);
  assert.equal(ed.w.count("SetProofThreats"), 1);
});

for (const focus of ["none", "field", "submitted", "newer"]) {
  for (const hide of [false, true]) {
    test(`a pending allowance keeps the turn with ${focus} focus metadata (hide: ${hide})`, async () => {
      const w = await open(true);
      const answer = w.hold();
      const { version, editEpoch } = w.snapshot();
      await w.act({ event: "draft", key: BLACK, edit: 1, value: "2" });
      await w.act({ event: "change", key: BLACK, edit: 1, value: "2" });
      // The tool may still show an editable field while the main window has locked it.
      const text = focus === "submitted" ? { edit: 1, value: "2" } : focus === "newer" ? { edit: 2, value: "4" } : {};
      await w.act({ event: "click", key: "tsumego.toTrail", version, editEpoch,
        ...focus !== "none" && { field: BLACK, press: focus === "newer" ? 3 : 2, ...text } });
      const edit = focus === "newer" ? 4 : 3;
      await w.act({ event: "draft", key: WALL, edit, value: "3" });
      await w.act({ event: "change", key: WALL, edit, value: "3" });
      if (hide) await w.minimizeAndRestore();
      if (focus === "field") w.pauseViews();
      await answer();
      if (focus === "field") await w.resumeViews();
      assert.deepEqual(w.sent.map(c => c.op), ["SetProofThreats"]);
      assert.deepEqual(w.threats(), [2, 0]);
      await w.enter(WALL, "6");
      assert.equal(w.count("SetFrameSettings"), 0, "the wall control is no longer on the active page");
    });
  }
}

test("a repeated step message is inert and an older press cannot replace the next edit", async () => {
  const w = await open();
  const step = { key: `${WALL}.down`, field: WALL, press: 2, edit: 1, value: "5", event: "click" } as const;
  await w.act(step);
  await w.act(step);
  await w.act({ key: WALL, edit: 4, value: "7", event: "draft" });
  await w.act({ ...step, press: 3 });
  assert.deepEqual([w.value(WALL), w.frame().wallDistance, w.count("SetFrameSettings")], ["7", 4, 1]);
});

test("a step from the displayed number also survives a newer unconfirmed draft", async () => {
  const ed = await wallEditor();
  const step = ed.holdPress(`${WALL}.up`);
  await ed.type("7");
  await step();
  ed.refresh();
  assert.equal(ed.value(), "7");
  await ed.w.minimizeAndRestore();
  ed.refresh();
  assert.deepEqual([ed.value(), ed.w.frame().wallDistance, ed.w.count("SetFrameSettings")], ["6", 6, 2]);
});

const KOMI = "tsumego.studyKomiField";
const DEPTH = "tsumego.depth";
const RESET = "tsumego.resetKomi";

for (const delayed of [false, true]) {
  test(`reset with field focus ${delayed ? "before" : "after"} the komi view`, async () => {
    const w = await open(false, true);
    await w.enter(KOMI, "8.5");
    if (delayed) w.pauseViews();
    await w.enter(KOMI, "9.5");
    await w.press(RESET, KOMI);
    if (delayed) await w.resumeViews();
    assert.deepEqual([w.value(KOMI), w.komi()], ["6.5", 6.5]);
    assert.deepEqual(w.sent.map(c => c.op), ["SetStudyKomi", "SetStudyKomi", "ResetStudyKomi"]);
  });
}

test("a disabled reset cannot become admitted while waiting for a lock", async () => {
  const w = await open(false, true);
  w.pauseViews();
  await w.enter(KOMI, "9.5");
  await w.press(RESET, KOMI);
  await w.resumeViews();
  assert.equal(w.komi(), 9.5);
});

for (const field of [DEPTH, KOMI]) {
  test(`a button replaces the ${field} draft but not subsequent edits`, async () => {
    const w = await open(false, true);
    if (field === KOMI) await w.enter(KOMI, "8.5");
    await w.type(field, "7");
    const edit = field === KOMI ? 2 : 1;
    await w.press(field === DEPTH ? `${DEPTH}.4` : RESET, field, "7");
    assert.equal(w.snapshot().consumed[field], edit);
    await w.act({ key: field, event: "change", value: "7", edit });
    const expected = field === DEPTH ? 4 : 6.5;
    assert.deepEqual([w.value(field), field === DEPTH ? w.depth() : w.komi()], [String(expected), expected]);
    assert.deepEqual(w.sent.map(c => c.op), field === DEPTH ? ["SetStudyDepth"] : ["SetStudyKomi", "ResetStudyKomi"]);
    await w.enter(field, "7");
    assert.equal(field === DEPTH ? w.depth() : w.komi(), 7);
  });
}

for (const delayed of [false, true]) {
  test(`button focus: depth confirmation ${delayed ? "before" : "after"} the preset view`, async () => {
    const w = await open(false, true);
    if (delayed) w.pauseViews();
    await w.press(`${DEPTH}.4`);
    await w.enter(DEPTH, "8");
    if (delayed) await w.resumeViews();
    assert.deepEqual([w.value(DEPTH), w.depth()], ["8", 8]);
    assert.deepEqual(w.sent, [4, 8].map(depth => ({ op: "SetStudyDepth", depth })));
  });
}

test("reset from a button waits for its own view before the next confirmation", async () => {
  const w = await open(false, true);
  await w.enter(KOMI, "9.5");
  w.pauseViews();
  await w.press(RESET);
  await w.enter(KOMI, "9.5");
  assert.equal(w.komi(), 6.5);
  await w.resumeViews();
  assert.deepEqual([w.value(KOMI), w.komi()], ["9.5", 9.5]);
});

for (const skip of [false, true]) {
  test(`the same document's ${skip ? "later" : "matching"} view releases a second komi confirmation`, async () => {
    const w = await open(false, true);
    w.pauseViews();
    await w.enter(KOMI, "9.5");
    await w.enter(KOMI, "6.5");
    assert.equal(w.komi(), 9.5);
    await w.resumeViews(skip);
    assert.deepEqual([w.value(KOMI), w.komi()], ["6.5", 6.5]);
    assert.deepEqual(w.sent, [9.5, 6.5].map(komi => ({ op: "SetStudyKomi", komi })));
  });
}

test("an unchanged answer needs no view to accept another edit", async () => {
  const w = await open(false, true);
  await w.enter(KOMI, "13");
  await w.enter(KOMI, "9.5");
  assert.equal(w.komi(), 9.5);
});

for (const hidden of [false, true]) {
  for (const action of ["draft", "change", "step"]) {
    test(`${action} with komi view arriving ${hidden ? "while minimized" : "after restore"}`, async () => {
      const w = await open(false, true);
      w.pauseViews();
      await w.enter(KOMI, "9.5");
      await w.type(KOMI, "7.5");
      if (action === "change") await w.act({ key: KOMI, event: "change", value: "7.5", edit: 2 });
      if (action === "step") await w.press(`${KOMI}.up`, KOMI, "7.5");
      await w.minimizeAndRestore(hidden ? () => w.resumeViews() : undefined);
      if (!hidden) await w.resumeViews();
      const expected = action === "draft" ? [9.5] : [9.5, action === "step" ? 8 : 7.5];
      assert.deepEqual(w.sent, expected.map(komi => ({ op: "SetStudyKomi", komi })));
      assert.deepEqual([w.value(KOMI), w.komi()], [String(expected.at(-1)), expected.at(-1)]);
    });
  }
}

for (const viewFirst of [false, true]) {
  test(`restore cannot overtake an admitted confirmation (view first: ${viewFirst})`, async () => {
    const w = await open(false, true);
    const release = w.hold(viewFirst);
    await w.enter(KOMI, "9.5");
    await w.enter(KOMI, "7.5");
    await w.minimizeAndRestore();
    await w.enter(KOMI, "8");
    assert.equal(w.komi(), 9.5);
    await release();
    assert.deepEqual(w.sent, [9.5, 7.5, 8].map(komi => ({ op: "SetStudyKomi", komi })));
  });
}

for (const boundary of ["move", "modal"] as const) {
  test(`a queued komi cannot cross ${boundary} or block the new owner`, async () => {
    const w = await open(false, true);
    w.pauseViews();
    await w.enter(KOMI, "9.5");
    await w.enter(KOMI, "6.5");
    await w[boundary]();
    await w.resumeViews();
    assert.equal(w.komi(), 9.5);
    await w.enter(KOMI, "7");
    assert.deepEqual([w.komi(), w.count("SetStudyKomi")], [7, 2]);
  });
}

test("a second confirmation waits for the replaced record's view, not only the answer", async () => {
  const ed = await wallEditor(true);
  ed.w.delayView();
  await ed.type("3");
  await ed.tab();
  await ed.answer!();
  await settled();
  ed.refresh();
  assert.deepEqual([ed.value(), ed.w.frame().wallDistance, ed.w.count("SetFrameSettings")], ["3", 3, 2]);
});

test("Enter and Tab submit two wall distances even if a ko change finishes during the second edit", async () => {
  const { w, type, refresh, tab } = await wallEditor();
  const answer = w.hold();
  await w.enter(BLACK, "1");
  await type("2");
  await answer();
  refresh();
  assert.equal(w.frame().wallDistance, 5);
  await tab();
  assert.equal(w.frame().wallDistance, 2);
  await w.minimizeAndRestore();
  assert.equal(w.value(WALL), "2");
  assert.equal(w.count("SetFrameSettings"), 2);
});

for (const last of ["3", "6"]) {
  test(`the last ${last} survives an older 3 echoed at a new version before Tab`, async () => {
    const editor = await wallEditor();
    const { w } = editor;
    const answer = w.hold();
    await w.enter(BLACK, "1");
    await editor.type("3");
    editor.delay();
    await editor.type("4");
    await editor.type(last);
    await answer();
    editor.refresh();
    await editor.deliver();
    assert.equal(editor.value(), last);
    assert.equal(w.value(WALL), last);
    assert.equal(w.frame().wallDistance, 5);
    await editor.tab();
    await editor.tab();
    assert.equal(w.frame().wallDistance, Number(last));
    await w.minimizeAndRestore();
    assert.equal(w.value(WALL), last);
    assert.equal(w.count("SetFrameSettings"), 2);
  });
}

test("a rebuilt field keeps an edit still on its way to the main window", async () => {
  const editor = await wallEditor();
  editor.delay();
  await editor.type("6");
  editor.rebuild();
  assert.equal(editor.value(), "6");
  await editor.deliver();
  assert.equal(editor.w.frame().wallDistance, 5);
  await editor.tab();
  assert.equal(editor.w.frame().wallDistance, 6);
});

test("Tab racing a ko reply confirms just once, even if the old change arrives last", async () => {
  const editor = await wallEditor();
  const { w } = editor;
  const answer = w.hold();
  await w.enter(BLACK, "1");
  await editor.type("6");
  editor.delay();
  await editor.tab();
  await answer();
  editor.refresh();
  await editor.deliver(true);
  assert.equal(w.frame().wallDistance, 6);
  assert.equal(w.count("SetFrameSettings"), 2);
});

test("an old draft cannot revive a confirmed edit or replace a newer one", async () => {
  const w = await open();
  const draft = { key: WALL, edit: 1, value: "3", event: "draft" } as const;
  await w.act(draft);
  await w.act({ ...draft, event: "change" });
  await w.act(draft);
  await w.act({ ...draft, edit: 2, value: "4" });
  await w.act({ ...draft, event: "change" });
  assert.equal(w.value(WALL), "4");
  await w.minimizeAndRestore();
  assert.equal(w.value(WALL), "3");
  assert.equal(w.count("SetFrameSettings"), 1);
});

test("returning to the wall page shows the applied distance after an unconfirmed edit", async () => {
  const w = await open();
  await w.type(WALL, "3");
  await w.press("tsumego.toTrail", WALL, "3");
  await w.press("tsumego.more");
  assert.equal(w.value(WALL), "2");
  assert.equal(w.frame().wallDistance, 2);
});

for (const boundary of ["move", "minimizeAndRestore", "previous"] as const) {
  test(`an old draft and a delayed edit expire on ${boundary}`, async () => {
    const editor = await wallEditor();
    const { w } = editor;
    await editor.type("3");
    editor.delay();
    await editor.type("4");
    await w[boundary]();
    editor.refresh();
    await editor.deliver();
    await editor.tab();
    assert.equal(editor.value(), "5");
    assert.equal(w.frame().wallDistance, 5);
    assert.equal(w.count("SetFrameSettings"), 1);
  });
}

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
