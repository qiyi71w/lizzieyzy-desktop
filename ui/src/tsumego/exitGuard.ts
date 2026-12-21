// Leaving 死活分析 for another action (打开棋谱, 新建棋盘, 切换棋类, 人机对局, 引擎对战, AI 陪练): the core
// ends a session whose 原题面 is saved by itself and runs the action; with unsaved 原题面 it answers
// `TsumegoNeedsDiscardConfirmation` naming that problem and does nothing. Then the user is asked
// once: declining keeps the session and drops the action; agreeing ends the session without
// keeping that problem, then sends the action again for the record the session restored. An
// answer that comes after the problem changed (the question was open in another window) drops
// nothing and the action with it.
import type { Command, CommandResult, TsumegoMode } from "../contract/generated.ts";

export interface ExitGuardIo {
  dispatch(command: Command, record: number | null): Promise<CommandResult>;
  /** Asks whether to drop the unsaved 原题面 and go on with `command`, in the session's `mode`. */
  confirmLeave(command: Command, mode: TsumegoMode): Promise<boolean>;
  /** The record the last command replaced the open one with (the restored record after an exit). */
  replacedBy(): number | null;
}

/** Sends `command` for `record`, asking first when it would leave a session with unsaved 原题面.
 *  The answer is the action's own once it ran; a declined or outdated question answers the core's
 *  `TsumegoNeedsDiscardConfirmation`, which tells callers that nothing happened. 返回原谱
 *  (`TsumegoCommand::Exit`), the switch to 局部研究 (`SwitchMode`) and a capture or picture
 *  replacing 原题面 (`CheckImport`, `EnterCaptured`, `ImportProblem`) ask in their own words
 *  (panel.ts, pictures.ts), so they are passed through. */
export async function dispatchLeavingTsumego(command: Command, record: number | null, io: ExitGuardIo): Promise<CommandResult> {
  const result = await io.dispatch(command, record);
  const ownQuestion = command.type === "Tsumego" && ["Exit", "SwitchMode", "CheckImport", "EnterCaptured", "ImportProblem"].includes(command.op.op);
  if (result.type !== "TsumegoNeedsDiscardConfirmation" || ownQuestion) return result;
  if (!(await io.confirmLeave(command, result.mode))) return result;
  const exit = await io.dispatch({ type: "Tsumego", op: { op: "Exit", discard: result.problem } }, null);
  if (exit.type !== "Done") return exit;
  return io.dispatch(command, record === null ? null : io.replacedBy() ?? record);
}
