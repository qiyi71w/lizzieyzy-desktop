// 改题: the tools for the stones on the board, or on an empty board the ways to bring a problem in.
import { state } from "../app";
import type { Reason } from "../commands";
import type { Stone, TsumegoAnchor } from "../contract/generated";
import type { IconName } from "../design/icons";
import { product, t } from "../i18n";
import { openCaptureFrame } from "./dialogs";
import { box, capsule, caption, change, choices, greyed, iconSegment, type Part, section, segment, send, shell, text, ui } from "./parts";
import { openProblemPicture, pasteProblemPicture } from "./pictures";

/** Where problems come from, for the empty board and for 换一题. */
export const SOURCES: [key: string, name: string, act: () => void][] = [
  ["capture", "tsumegoCapture", () => void openCaptureFrame()],
  ["openPicture", "tsumegoOpenPicture", () => void openProblemPicture()],
  ["pastePicture", "tsumegoPastePicture", () => void pasteProblemPicture()],
];

/** Why 回到上一题 cannot be used now, or null when it can. */
export function noPrevious(): Reason | null {
  return state.view?.previous_problem ? null : { key: "tsumegoNoPrevious", product: true };
}

/** 回到上一题: the problem last left or replaced comes back as it was, and the one on the board takes
 *  its place. */
export async function previousProblem(): Promise<void> {
  if (noPrevious()) return;
  ui.note = null;
  await send({ op: "PreviousProblem" });
  shell.repaint();
}

/** Greys a 回到上一题 button while there is none, saying why. */
export function showPrevious(b: HTMLButtonElement): void {
  const reason = noPrevious();
  greyed(b, !!reason);
  b.title = reason ? product(reason.key) : "";
}

const ANCHORS: [TsumegoAnchor, string][] = [
  ["TopLeft", "tsumegoTopLeft"],
  ["TopRight", "tsumegoTopRight"],
  ["BottomLeft", "tsumegoBottomLeft"],
  ["BottomRight", "tsumegoBottomRight"],
  ["Center", "tsumegoCenter"],
];

const SHIFTS: [string, IconName, string, number, number][] = [
  ["left", "chevron-left", "tsumegoShiftLeft", -1, 0],
  ["up", "chevron-up", "tsumegoShiftUp", 0, -1],
  ["down", "chevron-down", "tsumegoShiftDown", 0, 1],
  ["right", "chevron-right", "tsumegoShiftRight", 1, 0],
];

/** 完成 (or Enter in 改题). An empty problem stays in 改题, whose page says what it needs. */
export async function finishTsumegoEditing(): Promise<void> {
  if (state.view?.tsumego?.problem_stone_count) await change({ op: "FinishProblem" });
}

export function editPage(): Part {
  // 原题面's own side to play: the wall, the verification and the engine all take it.
  const side = choices("tsumego.problemToPlay", product("tsumegoProblemToPlay"), [
    ["Black", t("TsumeGoFrame.rdoBlackToPlay")],
    ["White", t("TsumeGoFrame.rdoWhiteToPlay")],
  ], (color: Stone) => void change({ op: "SetProblemToPlay", color }));

  const previous = segment("tsumego.previous", t("Menu.previousTsumego"), () => void previousProblem());
  const empty = section(product("tsumegoImport"),
    box("ts-group", ...SOURCES.map(([key, name, act]) => capsule(`tsumego.${key}Cap`, "", segment(`tsumego.${key}`, product(name), act))),
      capsule("tsumego.previousCap", "", previous)),
    text("ts-hint", product("tsumegoEmptyProblem")));

  const clear = segment("tsumego.clear", product("tsumegoClearProblem"), () => void send({ op: "ClearProblem" }));
  clear.classList.add("danger");
  const position = product("tsumegoPosition");
  const align = capsule("tsumego.align", position, caption(position),
    ...ANCHORS.map(([anchor, key]) => segment(`tsumego.align.${anchor}`, product(key), () => void send({ op: "AlignProblem", anchor }))));
  const shift = capsule("tsumego.shift", "", ...SHIFTS.map(([name, glyph, key, dx, dy]) =>
    iconSegment(`tsumego.shift.${name}`, glyph, product(key), () => void send({ op: "NudgeProblem", dx, dy }))));
  const kept = text("ts-hint", product("tsumegoEditKeeps"));
  const tools = section(product("tsumegoEdit"),
    text("ts-hint", product("tsumegoEditHint")), kept,
    box("ts-group", align, shift, capsule("tsumego.clearCap", "", clear)));

  const el = box("ts-page", box("ts-scroll", empty, tools, box("ts-section", side.el)));
  return {
    el,
    show(s) {
      const none = !s.problem_stone_count;
      empty.hidden = !none;
      showPrevious(previous);
      tools.hidden = none;
      kept.hidden = !s.has_variations;
      side.set(s.problem_to_play);
    },
  };
}
