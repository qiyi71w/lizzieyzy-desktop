// 人机对弈 entries of the command catalog (Menu.java 棋局 menu 2952-3195, the double menu's game
// buttons 9094-9222, Input.java N / Enter / Alt+,), the 读秒 text and voices, and the game's
// one-shot messages. Rust owns the game; this module sends Game commands and shows its view.
import { registerViewHandler, run, state } from "../app";
import { COMMANDS, type CommandEntry } from "../commands";
import type { GameClockView, GameCommand, GameKind, GameNotice, Stone } from "../contract/generated";
import { message } from "../dialogs";
import { messageNoModal } from "../match/dialogs";
import "./failedSaves";
import { pdaSideButtonsShown } from "../chrome/toolbar";
import { setCandidates } from "../display/state";
import { plainJava } from "../engine/tuningText";
import { product, t } from "../i18n";
import { openNewAnaGame, openNewGame, openSetAiTime } from "./dialogs";
import { forbiddenStopText, gomokuEndText } from "./gomokuEnd";
import { categoryStopText } from "../engine/category";
import { playByoyomiSound } from "../sound/byoyomiSounds";

function game(op: GameCommand) {
  return run({ type: "Game", op });
}

/** Lizzie.leelaz.noAnalyze: the current engine cannot analyse (no engine counts as able). */
function noAnalyze(): boolean {
  const fg = state.view?.engine.foreground;
  return !!fg && !fg.can_analyse;
}

/** startAnalyzeGameDialogReserved: without analysis the Genmove dialog opens instead. */
function openAnalysisGame(): void {
  void (noAnalyze() ? openNewGame() : openNewAnaGame());
}

function cont(kind: GameKind, human: Stone): CommandEntry {
  return { run: () => void game({ type: "Continue", kind, human }) };
}

const inGame = () => !!state.view?.game;
/** applyDoubleMenuGameStatus: 结束对局 and 暂停/继续 serve 人机对弈 and a running 引擎对战 batch. */
const inGameOrMatch = () => !!state.view?.game || !!state.view?.engine_match;

Object.assign(COMMANDS, {
  "menu.newGenmoveGame": { run: () => void openNewGame() },
  // InfoMenuItem: the "?" beside it (the help icon, named by the information's title) shows
  // LizzieFrame.showAnalyzeGenmoveInfo.
  "menu.newAnalyzeModeGame": {
    run: openAnalysisGame,
    button: {
      icon: "help",
      label: () => t("LizzieFrame.aboutAnalyzeGenmoveInfoTitle"),
      run: () => void message(t("LizzieFrame.aboutAnalyzeGenmoveInfoTitle"), plainJava(t("LizzieFrame.aboutAnalyzeGenmoveInfo"))),
    },
  },
  // 续弈[AI执黑] is the human playing White (continueAiPlaying(.., playerIsB = false, ..)).
  "Menu.continueGenmoveGameAsWhite": cont("Genmove", "White"),
  "Menu.continueGenmoveGameAsBlack": cont("Genmove", "Black"),
  "Menu.continueAnalyzeGameAsWhite": cont("Analysis", "White"),
  "Menu.continueAnalyzeGameAsBlack": cont("Analysis", "Black"),
  "menu.setAiTime": { run: () => void openSetAiTime() },
  // 终止人机对局(空格): togglePonderMannul, which outside a game toggles the analysis.
  "game.stop-human": { run: () => void run({ type: "ToggleAnalysis" }) },
  // During 引擎对战 the same buttons end or pause the match (EngineGameDesktop.stop / togglePause).
  "toolbar.game-pause": { run: () => void (state.view?.engine_match ? run({ type: "Match", op: { type: "Pause" } }) : game({ type: "Pause" })), enabled: inGameOrMatch },
  "toolbar.game-stop": { run: () => void (state.view?.engine_match ? run({ type: "Match", op: { type: "Stop" } }) : game({ type: "End" })), visible: inGameOrMatch },
  // doubleMenuResign: no confirmation.
  "toolbar.game-resign": { run: () => void game({ type: "Resign" }), visible: inGame },
} satisfies Record<string, CommandEntry>);

/** Input.keyPressed VK_N (Alt with analysis: the 分析模式 dialog), VK_ENTER (续弈, Alt for 分析模式)
 *  and Alt+VK_COMMA (LizzieFrame.genmove). True when the key was handled. */
export function handleGameKey(e: KeyboardEvent): boolean {
  if (e.metaKey) return false;
  if (e.code === "KeyN") {
    if (e.altKey && !noAnalyze()) void openNewAnaGame();
    else void openNewGame();
    return true;
  }
  if (e.key === "Enter") {
    // A focused button takes its own Enter.
    if (e.target instanceof HTMLButtonElement || e.defaultPrevented) return false;
    void game({ type: "Continue", kind: e.altKey ? "Analysis" : "Genmove", human: null });
    return true;
  }
  if (e.code === "Comma" && e.altKey) {
    void game({ type: "EngineMove" });
    return true;
  }
  return false;
}

/** drawContDownForHuman's text: 时间m:s (while main time is left) and 读秒s(times). */
export function clockText(c: GameClockView): string {
  const main = c.minutes > 0 || c.seconds > 0 ? `${t("Byoyomi.time")}${c.minutes}:${c.seconds} ` : "";
  const byo = c.byo_seconds >= 0 ? ` ${t("Byoyomi.byoyomi")}${c.byo_seconds}(${c.byo_times})` : "";
  return main + byo;
}

/** Utils.showMsg text: the prefix (the engine name for Leelaz.resign), then the message. A game's
 *  激进度 notice names the toolbar's 黑方／白方 while they are shown, else the 引擎参数 window. */
function noticeText(n: GameNotice): string {
  const toolbar = pdaSideButtonsShown();
  const text: Record<string, string> = {
    "LizzieFrame.startContinueGame": t("LizzieFrame.startContinueGame"),
    "LizzieFrame.passInGameTip": t("LizzieFrame.passInGameTip"),
    "LizzieFrame.sendTimes.kataGoTimeMismatch": t("LizzieFrame.sendTimes.kataGoTimeMismatch"),
    "EngineManager.parseAdvcanceTimeSettingsFailed": t("EngineManager.parseAdvcanceTimeSettingsFailed"),
    "Leelaz.blackWinAiResign": t("Leelaz.blackWinAiResign"),
    "Leelaz.whiteWinAiResign": t("Leelaz.whiteWinAiResign"),
    "Leelaz.resign": t("Leelaz.resign"),
    "Byoyomi.timeOutBlack": t("Byoyomi.timeOutBlack"),
    "Byoyomi.timeOutWhite": t("Byoyomi.timeOutWhite"),
    "product.pdaFavorsHumanBlack": product(toolbar ? "pdaFavorsHumanBlack" : "pdaFavorsHumanBlackParams"),
    "product.pdaFavorsHumanWhite": product(toolbar ? "pdaFavorsHumanWhite" : "pdaFavorsHumanWhiteParams"),
  };
  const body = text[n.message_key] ?? t(n.message_key);
  return n.prefix ? `${n.prefix} ${body}` : body;
}

/** The game whose candidate boxes were set: the dialog's 显示黑/白 when it starts
 *  (toolbar.setChkShowBlack/White), both shown again once it is over (stopAiPlayingAndPolicy). */
let candidatesFor: number | null = null;
/** The game whose Gomoku end was told (a view keeps the last outcome). */
let endTold: number | null = null;

registerViewHandler((view) => {
  // The 激进度 notices come once the game is on: they leave the board and its clock usable.
  for (const n of view.game_notices) {
    if (n.message_key.startsWith("product.pdaFavorsHuman")) messageNoModal(noticeText(n));
    else void message(t("Message.title"), noticeText(n));
  }
  // A Gomoku game ended by its rules (five, full board, two passes in a row) or stopped on the
  // engine's 禁手点, or a game whose engine, once started, reported another 引擎类别.
  const o = view.game_outcome;
  if (o && o.game !== endTold && (o.end === "Five" || o.end === "Draw" || o.end === "ForbiddenMove" || o.end === "CategoryMismatch")) {
    endTold = o.game;
    if (o.category_stop) void message(t("Message.title"), categoryStopText(o.category_stop), "warning");
    else if (o.forbidden) void message(t("Message.title"), forbiddenStopText(o.forbidden, product("gomokuTheEngine")), "warning");
    else void message(t("Message.title"), gomokuEndText(o.result?.startsWith("B") ? "Black" : o.result?.startsWith("W") ? "White" : null, o.draw));
  }
  // Utils.playByoyomi: configured 读秒声 (or built-in assets/sound/<n>.wav) on its own channel.
  for (const n of view.byoyomi_voices) playByoyomiSound(n, view.settings.byoyomi_sounds);
  const g = view.game;
  if (g && g.id !== candidatesFor) {
    candidatesFor = g.id;
    setCandidates(g.show_black, g.show_white);
  } else if (!g && candidatesFor !== null) {
    candidatesFor = null;
    setCandidates(true, true);
  }
});
