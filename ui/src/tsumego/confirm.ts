// The one question before unsaved 原题面 is dropped: on 返回原谱, before another action (打开棋谱,
// 新建棋盘, 切换棋类, 人机对局, 引擎对战, AI 陪练) ends the session, before a capture or a problem
// picture replaces it, and before switching to 局部研究 goes back to the position the problem came
// from.
// Staying is the default answer; each button names what it does.
import { dispatch, lastReplaced } from "../contract/client";
import { ask } from "../dialogs";
import { product } from "../i18n";
import type { ExitGuardIo } from "./exitGuard";
import "./text";
import "./calibration/text";

const QUESTIONS = {
  back: ["tsumegoDiscardOnBack", "tsumegoDiscardAndBack"],
  leave: ["tsumegoDiscardOnLeave", "tsumegoDiscardAndContinue"],
  capture: ["tsumegoDiscardOnCapture", "tsumegoDiscardAndCapture"],
  study: ["tsumegoDiscardOnStudy", "tsumegoDiscardAndStudy"],
  picture: ["tsumegoDiscardOnPicture", "tsumegoDiscardAndImport"],
} as const;

/** Asks whether to drop the unsaved 原题面: `back` for 返回原谱, `leave` before another action,
 *  `capture` before a capture replaces it, `picture` before a problem picture (打开图片, 粘贴图片
 *  识图) does, `study` before switching to 局部研究. */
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
