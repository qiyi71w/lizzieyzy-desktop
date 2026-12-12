// The one question before unsaved 原题面 is dropped: on 返回原谱, before another action (打开棋谱,
// 新建棋盘, 切换棋类, 人机对局, 引擎对战, AI 陪练) ends the session, and before a capture replaces it.
// Staying is the default answer; each button names what it does.
import { dispatch, lastReplaced } from "../contract/client";
import { ask } from "../dialogs";
import { product } from "../i18n";
import type { ExitGuardIo } from "./exitGuard";
import "./text";

const QUESTIONS = {
  back: ["tsumegoDiscardOnBack", "tsumegoDiscardAndBack"],
  leave: ["tsumegoDiscardOnLeave", "tsumegoDiscardAndContinue"],
  capture: ["tsumegoDiscardOnCapture", "tsumegoDiscardAndCapture"],
} as const;

/** Asks whether to drop the unsaved 原题面: `back` for 返回原谱, `leave` before another action,
 *  `capture` before a capture replaces it. */
export function confirmDiscardProblem(kind: keyof typeof QUESTIONS): Promise<boolean> {
  const [text, discard] = QUESTIONS[kind];
  const body = document.createElement("div");
  body.textContent = product(text);
  return ask(product("tsumegoBar"), body, product(discard), product("tsumegoStay"), true);
}

/** What a window sends its commands through so that one ending a session asks first
 *  (exitGuard.ts dispatchLeavingTsumego). */
export const tsumegoExitIo: ExitGuardIo = {
  dispatch,
  confirmLeave: () => confirmDiscardProblem("leave"),
  replacedBy: () => lastReplaced()?.document ?? null,
};
