// 局部研究's page of the panel as views arrive: how to mark an area, and the komi's buttons while
// 平衡贴目 waits for a lead.
import assert from "node:assert/strict";
import { test } from "node:test";
import type { TsumegoCommand, TsumegoStudyView } from "../src/contract/generated.ts";
import { channel, type Element } from "./panelParts.ts";

// Not static imports: the modules resolve only with the hooks of panelParts.ts in place.
const { studyPage } = await import("../src/tsumego/study.ts");
const { shell } = await import("../src/tsumego/parts.ts");

const AREA = { from: { x: 0, y: 0 }, to: { x: 1, y: 1 } };

function page() {
  const sent: TsumegoCommand["op"][] = [];
  channel.run = async (command: { op: TsumegoCommand }) => {
    sent.push(command.op.op);
    return { type: "Done" };
  };
  const part = studyPage();
  const el = part.el as unknown as Element;
  const view = (patch: Partial<TsumegoStudyView> = {}) => {
    const study: TsumegoStudyView = {
      regions: [], depth: 8, to_play: "Black", origin_to_play: "Black", komi: 6.5, komi_locked: false, balancing: false,
      balance_unavailable: null, secondary_unrestricted: false, ...patch,
    };
    const tsumego = { analysis: "Running", origin_komi: 6.5, origin_has_moves: true, study };
    channel.state.view = { tsumego };
    part.show(tsumego as never);
  };
  view();
  const hidden = (key: string) => {
    const within = (e: Element): boolean | undefined =>
      e.dataset.key === key ? e.hidden : e.children.map((c) => (c.find?.(key) ? e.hidden || within(c) : undefined)).find((h) => h !== undefined);
    return within(el);
  };
  return { sent, view, hidden, hints: () => el.find("tsumego.studyHint")!.children.length, press: (key: string) => el.find(key)!.dispatchEvent(new Event("click")) };
}

test("局部研究 says how to mark an area while it has none", () => {
  const s = page();
  assert.equal(s.hints(), 1);
  s.view({ regions: [AREA] });
  assert.equal(s.hints(), 0);
  s.view();
  assert.equal(s.hints(), 1);
});

test("a locked komi can be put back while 平衡贴目 waits, and 取消 is there only then", () => {
  const s = page();
  s.view({ komi: 12.5, komi_locked: true });
  assert.deepEqual([s.hidden("tsumego.cancelBalance"), s.hidden("tsumego.resetKomi")], [true, false]);
  s.view({ komi: 12.5, komi_locked: true, balancing: true });
  assert.deepEqual([s.hidden("tsumego.cancelBalance"), s.hidden("tsumego.resetKomi")], [false, false]);
  s.press("tsumego.resetKomi");
  assert.deepEqual(s.sent, ["ResetStudyKomi"]);
});

test("取消 asks for no keyboard: who presses it by the mouse keeps the control in use", () => {
  const s = page();
  const asked: string[] = [];
  shell.focus = (key) => void asked.push(key);
  s.view({ balancing: true });
  s.press("tsumego.cancelBalance");
  assert.deepEqual([s.sent, asked], [["CancelBalanceKomi"], []]);
});
