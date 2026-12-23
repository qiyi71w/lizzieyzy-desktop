// 墙面间距 in the panel's wall section while the core's answer and the next view arrive in either
// order. The section runs on the few element features it uses; the command channel is the test's.
import assert from "node:assert/strict";
import { registerHooks } from "node:module";
import { test } from "node:test";
import type { CommandResult, TsumegoFrameSettings } from "../src/contract/generated.ts";

class Element extends EventTarget {
  dataset: Record<string, string> = {};
  attributes = new Map<string, string>();
  classes = new Set<string>();
  children: Element[] = [];
  className = "";
  value = "";
  textContent = "";
  hidden = false;
  classList = {
    toggle: (name: string, on: boolean) => void (on ? this.classes.add(name) : this.classes.delete(name)),
    remove: (name: string) => void this.classes.delete(name),
    contains: (name: string) => this.classes.has(name),
  };
  setAttribute(name: string, value: string) { this.attributes.set(name, value); }
  getAttribute(name: string) { return this.attributes.get(name) ?? null; }
  removeAttribute(name: string) { this.attributes.delete(name); }
  append(...items: Element[]) { this.children.push(...items); }
  replaceChildren(...items: Element[]) { this.children = items; }
  find(name: string): Element | undefined {
    return this.dataset.key === name || this.dataset.name === name ? this : this.children.map((c) => c.find?.(name)).find(Boolean);
  }
}

const channel = {
  state: { view: null as unknown },
  run: async (_command: { op: { settings: TsumegoFrameSettings } }): Promise<CommandResult | null> => null,
};
Object.assign(globalThis, { document: { createElement: () => new Element(), activeElement: null }, channel });
const STANDINS: [RegExp, string][] = [
  [/\/app$/, "export const { state } = globalThis.channel; export const run = (c) => globalThis.channel.run(c);"],
  [/\/icons$/, "export const icon = () => document.createElement('svg');"],
  [/\/paint$/, "export const coordinateLabels = () => ({});"],
];
registerHooks({
  resolve(specifier, context, next) {
    const standin = STANDINS.find(([name]) => name.test(specifier));
    if (standin) return { url: `data:text/javascript,${encodeURIComponent(standin[1])}`, shortCircuit: true };
    if (specifier.startsWith(".") && !/\.\w+$/.test(specifier)) {
      return next(specifier.endsWith("i18n") ? `${specifier}/index.ts` : `${specifier}.ts`, context);
    }
    return next(specifier, context);
  },
});
// Not a static import: the module resolves only with the hooks above in place.
const { wallSection } = await import("../src/tsumego/wall.ts");

const FAILED: CommandResult = { type: "TsumegoNotFramed", reason: { type: "AllEdgesTouched" } };
/** Lets what waited for an answer run. */
const settled = () => new Promise(setImmediate);

/** The section over a wall at distance 2, and the answers it waits for, oldest first. */
function section() {
  const answers: ((result: CommandResult | null) => void)[] = [];
  const sent: TsumegoFrameSettings[] = [];
  channel.run = (command) => {
    sent.push(command.op.settings);
    const { promise, resolve } = Promise.withResolvers<CommandResult | null>();
    answers.push(resolve);
    return promise;
  };
  const wall = wallSection();
  /** Shows a view of document `id` with the wall at `wallDistance`. */
  const view = (wallDistance = 2, id = 1) => {
    const tsumego = {
      phase: "Analyzing", board_size: { width: 19, height: 19 }, wall_distance_min: 1, wall_distance_max: 16,
      frame: { attacker: "Auto", koThreat: "None", wallDistance, allowBoxOnly: false },
      applied: { attacker: "Black", to_play: "Black", komi: 7.5, no_room: [], allow_box_only: false, problem_points: [], ko_threat_points: [] },
      trail: { steps: [], shown: 0, hidden: 0 },
    };
    channel.state.view = { document: { id }, tsumego };
    wall.show(tsumego as never);
  };
  view();
  const el = wall.el as unknown as Element;
  const field = el.find("tsumego.wall")!;
  /** Enters `value` as leaving the field does. */
  const enter = (value: string) => {
    field.value = value;
    field.dispatchEvent(new Event("change"));
  };
  const shown = () => ({ value: field.value, invalid: field.classes.has("invalid"), notes: el.find("tsumego.distanceNotes")!.children.length });
  return { answers, sent, view, field, enter, shown, press: (key: string) => el.find(key)!.dispatchEvent(new Event("click")), clear: () => wall.clear() };
}

const REFUSED = { value: "16", invalid: true, notes: 1 };

test("a wall distance refused after the next view came is still there, marked, with its reason", async () => {
  const s = section();
  s.enter("16");
  s.view();
  assert.equal(s.field.value, "16");
  s.answers[0](FAILED);
  await settled();
  assert.deepEqual(s.shown(), REFUSED);
  s.view();
  assert.deepEqual(s.shown(), REFUSED);
});

test("and so it is when the answer comes before the view", async () => {
  const s = section();
  s.enter("16");
  s.answers[0](FAILED);
  await settled();
  s.view();
  assert.deepEqual(s.shown(), REFUSED);
});

test("an answer marks and replaces nothing but the distance it is about", async () => {
  const s = section();
  s.enter("16");
  s.enter("3");
  s.answers[0](FAILED);
  await settled();
  s.view();
  assert.deepEqual(s.shown(), { value: "3", invalid: false, notes: 0 });
  // An option pressed meanwhile goes with the later distance.
  s.press("tsumego.ko.Both");
  assert.deepEqual(s.sent.at(-1), { attacker: "Auto", koThreat: "Both", wallDistance: 3, allowBoxOnly: false });
  s.view(3, 2);
  s.answers[1]({ type: "Done" });
  s.answers[2]({ type: "Done" });
  await settled();
  assert.deepEqual(s.shown(), { value: "3", invalid: false, notes: 0 });
  // Taken, the field follows the distance in use again.
  s.view(5, 3);
  assert.equal(s.field.value, "5");
});

test("an answer for a session left meanwhile says nothing in the next one", async () => {
  const s = section();
  s.enter("16");
  s.clear();
  s.view(1, 2);
  assert.equal(s.field.value, "1");
  s.enter("16");
  s.answers[0](FAILED);
  await settled();
  assert.deepEqual(s.shown(), { value: "16", invalid: false, notes: 0 });
});
