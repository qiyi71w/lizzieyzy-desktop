// UI controller: holds the latest projection from Rust and sends workbench commands in order,
// so a quick Down/Up pair can never be applied in the opposite order.
import { dispatch, lastReplaced, nativeDialog, OTHER_RECORD } from "./contract/client";
import type { CoachLevelView, Command, CommandResult, CommentLabels, ExportKind, Navigation, StoneSound, TreeNodeView, WorkbenchView } from "./contract/generated";
import { ask, confirm, message, timedMessage } from "./dialogs";
import { product, registerProduct, t } from "./i18n";
import { tuningText } from "./engine/tuningText";
import { contributionText } from "./contribution/text";
import { errorText } from "./errorText";
import { players, type PlayerWords } from "./workbench/wording";
import "./ogskifu/text";
import { isUnavailableRefusal } from "./availability/table";
import "./availability/text";
import { followByoyomiSounds } from "./sound/byoyomiSounds";
import { followStoneSounds, playStoneSound } from "./sound/stoneSounds";

/** A file open whose file is not there (the core's FILE_NOT_FOUND); `{0}` is the full path. Java
 *  says failedToOpenFile for this as for any failure. */
registerProduct({
  ZhCn: { fileNotFound: "找不到文件：\n{0}" },
  ZhTw: { fileNotFound: "找不到檔案：\n{0}" },
  EnUs: { fileNotFound: "File not found:\n{0}" },
  JaJp: { fileNotFound: "ファイルが見つかりません：\n{0}" },
  KoKr: { fileNotFound: "파일을 찾을 수 없습니다:\n{0}" },
  ThTh: { fileNotFound: "ไม่พบไฟล์:\n{0}" },
});

/** 棋类 changes only on a record without moves and setup stones (the core's
 *  GAME_TYPE_NEEDS_EMPTY_RECORD). */
registerProduct({
  ZhCn: { gameTypeNeedsEmptyRecord: "棋谱中已有落子或摆子，棋类不能再改。要换棋类，请新建棋谱。" },
  ZhTw: { gameTypeNeedsEmptyRecord: "棋譜中已有落子或擺子，棋類不能再改。要換棋類，請新建棋譜。" },
  EnUs: { gameTypeNeedsEmptyRecord: "This game record already has moves or setup stones, so its game type can't change. To switch game types, create a new game record." },
  JaJp: { gameTypeNeedsEmptyRecord: "この棋譜にはすでに着手か配置した石があるため、ゲームの種類は変更できません。種類を変えるには新しい棋譜を作成してください。" },
  KoKr: { gameTypeNeedsEmptyRecord: "이 기보에는 이미 착수나 배치한 돌이 있어 게임 종류를 바꿀 수 없습니다. 종류를 바꾸려면 새 기보를 만드세요." },
  ThTh: { gameTypeNeedsEmptyRecord: "บันทึกหมากนี้มีการเดินหรือหมากที่วางไว้แล้ว จึงเปลี่ยนประเภทเกมไม่ได้ หากต้องการเปลี่ยนประเภทเกม ให้สร้างบันทึกหมากใหม่" },
});

export const APP_TITLE = "LizzieYzy Next";

export const state = {
  view: null as WorkbenchView | null,
  nodes: new Map<number, TreeNodeView>(),
  root: 0,
  /** Nodes on the current line: from the root through the current one to the core's `line_end`. */
  line: new Set<number>(),
  /** Node count of the main line (first children from the root). */
  mainLineNodes: 1,
  /** Last stone sound requested and how many were requested (reported to acceptance automation). */
  lastSound: null as StoneSound | null,
  soundRequests: 0,
  /** Every HumanSL opponent, weakest first: the catalogue of the last full view. */
  humanSlLevels: [] as readonly CoachLevelView[],
};

const listeners: (() => void)[] = [];
export function subscribe(listener: () => void): void {
  listeners.push(listener);
}

const viewHandlers = new Set<(view: WorkbenchView) => void>();
/** Feature-owned one-shot notices and presentation state stay outside the controller. Returns what
 *  ends the subscription; a handler that ends its own (or another's) while a view is handed out is
 *  not called again, and the rest still are. */
export function registerViewHandler(handler: (view: WorkbenchView) => void): () => void {
  viewHandlers.add(handler);
  return () => void viewHandlers.delete(handler);
}

/** The node after `node` on the current line: in 试下 the selected line's, whichever child that is;
 *  elsewhere the first child. */
export function nextOnLine(node: number): number | undefined {
  return state.nodes.get(node)?.children.find((n) => state.line.has(n));
}

/** Applies a published view; stale ones (lower `seq`) are ignored. */
export function apply(view: WorkbenchView): void {
  if (state.view && view.seq <= state.view.seq) return;
  if (view.tree) {
    state.nodes = new Map(view.tree.nodes.map((n) => [n.id, n]));
    state.root = view.tree.nodes.find((n) => n.parent === null)?.id ?? 0;
    let count = 1;
    for (let n = state.root; state.nodes.get(n)?.children.length; n = state.nodes.get(n)!.children[0]) count++;
    state.mainLineNodes = count;
  }
  if (view.human_sl_levels) state.humanSlLevels = view.human_sl_levels;
  const line = new Set(view.position.path);
  for (let n: number | null = view.position.line_end; n !== null && !line.has(n); n = state.nodes.get(n)?.parent ?? null) line.add(n);
  state.line = line;
  state.view = view;
  const outcome = view.open_outcome;
  if (outcome?.type === "Failed") {
    // Files: failedToOpenFile (LizzieFrame.java:17160-17165) under the message title, where Java's
    // option pane says "Error" in every language; pasted records: the Message dialog with
    // KifuLoad.failed + reason (4764-4777, Message.java:25).
    if (outcome.message_key === "KifuLoad.failed") message(t("Message.title"), `${t("KifuLoad.failed")}${outcome.detail}`, "error");
    // openFile during a game (LizzieFrame.java:5134-5138): Utils.showMsg(openFileFailed.inGame).
    else if (outcome.message_key === "LizzieFrame.openFileFailed.inGame") message(t("Message.title"), t("LizzieFrame.openFileFailed.inGame"));
    // An OGS link from 打开在线链接 whose game was not downloaded (OgsKifuImport.tryOpen →
    // failKifuLoad); OGS refusing requests for now has its own message.
    else if (outcome.message_key === "OgsKifuImport.failed") message(t("Message.title"), t("OgsKifuImport.failed"), "error");
    else if (outcome.message_key === "ogsRecordRateLimited") message(t("Message.title"), product("ogsRecordRateLimited"), "error");
    // A file that is not there (moved, deleted, its drive not connected): its path, not the
    // general failure.
    else if (outcome.message_key === "fileNotFound") message(t("Message.title"), product("fileNotFound", outcome.detail), "error");
    else message(t("Message.title"), t("LizzieFrame.prompt.failedToOpenFile"), "error");
  }
  // SgfSaveCoordinator.showFailure: Utils.showMsg(saveFileFailed); a success shows nothing.
  if (view.save_outcome?.type === "Failed") message(t("Message.title"), t("LizzieFrame.saveFileFailed"), "error");
  followStoneSounds(view.settings.stone_sounds);
  followByoyomiSounds(view.settings.byoyomi_sounds);
  for (const sound of view.sounds) {
    state.lastSound = sound;
    state.soundRequests++;
    playStoneSound(sound, view.settings.stone_sounds.volume);
  }
  for (const handler of viewHandlers) handler(view);
  listeners.forEach((l) => l());
}

let queue: Promise<unknown> = Promise.resolve();
// While text history is busy, capture decisions can pass the disk wait. Keep
// them together: a delayed Allow must never be dispatched after a later Revoke.
let historyWait: { capture: Promise<unknown>; last: Promise<unknown> } | undefined;

/** Refusals Java says in a 3 s message rather than a dialog: a desktop move during Web 试下
 *  (LizzieFrame.showTrialBlockedHint) and a delete during an AI 陪练 game
 *  (HumanSlGameController.showDeleteBlockedHint). */
const TIMED_REFUSALS: Record<string, true> = {
  "LizzieFrame.webTrialDesktopBlocked": true,
  "HumanSlGame.deleteBlocked": true,
};

/** The record taken by what is running now (sendingFor). */
let taken: { record: number | null } | null = null;

/** The record this page's commands are sent for: the one it shows, or the one a command of its
 *  own just made in its place while the view showing that one is still on its way. A dialog
 *  takes it when it opens and sends its commands for that record; everything else is sent for
 *  the record shown when the user acted. Null before the first view. */
export function shownRecord(): number | null {
  if (taken) return taken.record;
  const view = state.view;
  if (!view) return null;
  const made = lastReplaced();
  return made && view.seq <= made.after ? made.document : view.document.id;
}

/** Runs `action` with the commands it issues sent for `record`, taken earlier (a popup's item
 *  runs for the record shown when the popup opened). */
export function sendingFor(record: number | null, action: () => void): void {
  const before = taken;
  taken = { record };
  try {
    action();
  } finally {
    taken = before;
  }
}

/** Runs `action`, what an input from another window does, with the commands it issues sent for
 *  the record that window showed (`record`, null when it had shown none): what it paints arrives
 *  after this window's views, so it may still show the record that was open before. While both
 *  show the same record that is the one this window sends for (shownRecord). */
export function sendingForWindow(record: number | null, action: () => void): void {
  const same = record === null || record === state.view?.document.id;
  sendingFor(same ? shownRecord() : record, action);
}

/** Resolves once the page shows another record than `record`. A command answered `OTHER_RECORD`
 *  (contract/client.ts) tells that the core has another record open: its view is here or on its
 *  way, and what a dialog undoes as it closes reads that record's state, not the one it was
 *  opened on. */
export function anotherRecordShown(record: number | null): Promise<void> {
  const { promise, resolve } = Promise.withResolvers<void>();
  const shows = () => state.view?.document.id !== record;
  if (shows()) resolve();
  else {
    const stop = registerViewHandler(() => {
      if (!shows()) return;
      stop();
      resolve();
    });
  }
  return promise;
}

// Only synchronous requests from this control activation carry its displayed position.
let toolPosition: { revision: number; node: number; numberView?: number } | undefined;
export function fromTool(view: WorkbenchView, activate: () => void) {
  const before = queue;
  const previous = toolPosition;
  const position: NonNullable<typeof toolPosition> = { revision: view.document.revision, node: view.position.node };
  toolPosition = position;
  try { activate(); } finally { toolPosition = previous; }
  // A subsequent number must bind to the view produced by this activation.
  return queue === before ? undefined : queue.then(() => position.numberView);
}

/** Sends a command for `record` (the record shown now unless
 *  the caller took it earlier, as a dialog does when it opens). Errors are shown, not thrown. A
 *  refusal is shown too, unless `presented` returns true for its message key: the caller then
 *  shows it. */
export function run(command: Command, record: number | null = shownRecord(), presented?: (key: string) => boolean): Promise<CommandResult | null> {
  const position = toolPosition;
  const capture = command.type === "ReadBoard" && command.op.type === "Capture";
  const before = capture && historyWait ? historyWait.capture : queue;
  const next = before.then(async () => {
    try {
      const result = position && command.type === "Tsumego"
        ? await dispatch(command, record, position)
        : await dispatch(command, record);
      if (position && result === OTHER_RECORD) return null;
      if (result.type === "Refused" && !presented?.(result.message_key)) {
        const messages: Record<string, string> = {
          "SetKataRules.notKataGoHint": t("SetKataRules.notKataGoHint"),
          "LizzieFrame.setParamNoEngineHint": t("LizzieFrame.setParamNoEngineHint"),
          "LizzieFrame.setParamsWarning": t("LizzieFrame.setParamsWarning"),
          "product.consoleBoardCommand": product("consoleBoardCommand"),
          "product.importStale": product("importStale"),
          "product.importNeedsReplace": product("importNeedsReplace"),
          "product.quickLinkFailed": product("quickLinkFailed"),
          "product.textSave": `${t("DiagnosticsDialog.exportFailure")} ${product("textSave")}`,
          "product.textFailed": product("textFailed"),
          "product.textInUse": product("textInUse"),
          "LizzieFrame.setupEditRequiresRootOnly": t("LizzieFrame.setupEditRequiresRootOnly"),
          "LizzieFrame.setupModeRequiresRootOnly": t("LizzieFrame.setupModeRequiresRootOnly"),
          "EngineManager.setupModeActive": t("EngineManager.setupModeActive"),
          "SpinAndMirror.noneSquareError": t("SpinAndMirror.noneSquareError"),
          // What 死活分析 refuses while it runs (返回原谱 or 保留到主棋盘 first).
          "product.tsumegoActionUnavailable": product("tsumegoActionUnavailable"),
          "product.tsumegoEmptyProblem": product("tsumegoEmptyProblem"),
          // 死活分析 waits for the move the engine is choosing for the record.
          "product.tsumegoEngineMoving": product("tsumegoEngineMoving"),
          // 局部研究's 平衡贴目 without an engine that gives a score lead.
          "product.tsumegoBalanceNoEngine": product("tsumegoBalanceNoEngine"),
          "product.tsumegoBalanceNotKataGo": product("tsumegoBalanceNotKataGo"),
          // 人机对弈 refusals (the game's gate and the 新对局 dialogs).
          "LizzieFrame.waitEngineLoadingHint": t("LizzieFrame.waitEngineLoadingHint"),
          "LizzieFrame.openFileFailed.inGame": t("LizzieFrame.openFileFailed.inGame"),
          "NewAnaGameDialog.wrongAiMoveSettings": t("NewAnaGameDialog.wrongAiMoveSettings"),
          "NewAnaGameDialog.noEngineHint": t("NewAnaGameDialog.noEngineHint"),
          "AnalysisSettings.reuseStatus.play_mode": t("AnalysisSettings.reuseStatus.play_mode"),
          "DesktopTimeControl.websocketAdvancedUnsupported": t("DesktopTimeControl.websocketAdvancedUnsupported"),
          // AI 陪练 refusals (a game on, the model missing).
          "LizzieFrame.engineGameStopFirstHint": t("LizzieFrame.engineGameStopFirstHint"),
          "HumanSlGame.missingModelDownloadPrompt": t("HumanSlGame.missingModelDownloadPrompt"),
          "product.humanSlNoMove": product("humanSlNoMove"),
          // Engine-taking modes while a viewer's Web 试下 holds the engine.
          "AnalysisSettings.reuseStatus.application_exclusive_mode": t("AnalysisSettings.reuseStatus.application_exclusive_mode"),
          // 激进度 / 广度 refusals: the engine is busy with something else.
          "Fox.conflict": t("Fox.conflict"),
          "AnalysisSettings.reuseStatus.engine_game": t("AnalysisSettings.reuseStatus.engine_game"),
          "AnalysisSettings.reuseStatus.human_sl_game": t("AnalysisSettings.reuseStatus.human_sl_game"),
          "AnalysisSettings.reuseStatus.engine_state_unrestored": t("AnalysisSettings.reuseStatus.engine_state_unrestored"),
          "AnalysisSettings.reuseStatus.readboard_gma": t("AnalysisSettings.reuseStatus.readboard_gma"),
          "AnalysisSettings.reuseStatus.missing_capability": t("AnalysisSettings.reuseStatus.missing_capability"),
          "AnalysisSettings.reuseStatus.existing_lease": t("AnalysisSettings.reuseStatus.existing_lease"),
          // 规则面板 确定 while 整盘分析 starts or runs.
          "WholeGameAnalysis.conflict.analysis": t("WholeGameAnalysis.conflict.analysis"),
          // 断开智子引擎 while a 智子 engine is starting, switching or held by a task.
          "RemoteCompute.zhiziSession.blocked": t("RemoteCompute.zhiziSession.blocked"),
          // 对局参数: 继续 before a revision was confirmed, and a revision the core refused.
          "EngineGameParameters.resumeBlocked": t("EngineGameParameters.resumeBlocked"),
          "EngineGameParameters.notPlaying": t("EngineGameParameters.notPlaying"),
          "EngineGameParameters.invalidWrn": t("EngineGameParameters.invalidWrn"),
          "EngineGameParameters.invalidPda": t("EngineGameParameters.invalidPda"),
          "EngineGameParameters.rejected": t("EngineGameParameters.rejected"),
          // 棋类 of a record that already has moves or setup stones.
          "product.gameTypeNeedsEmptyRecord": product("gameTypeNeedsEmptyRecord"),
          // A game or engine match with an engine of another 引擎类别 than the record needs.
          "product.playCategoryMismatch": product("playCategoryMismatch"),
          // A game, engine match or analysis command naming an entry removed meanwhile.
          "product.chosenEngineGone": product("chosenEngineGone"),
          // 闪电分析 / 整盘精析 borrowing a foreground engine paused for 棋类不符.
          "product.categoryMismatchPaused": product("categoryMismatchPaused"),
          "product.zhiziWeightMismatchPaused": product("zhiziWeightMismatchPaused"),
          // 开局库: another rule than the record's, deleted meanwhile, the built-in one deleted.
          "product.openingLibraryRuleMismatch": product("openingLibraryRuleMismatch"),
          "product.openingLibraryMissing": product("openingLibraryMissing"),
          "product.openingLibraryBuiltin": product("openingLibraryBuiltin"),
        };
        // 跑谱贡献 refusals: Java keys and the product's unsupported-package text. A feature the
        // record's 棋类 cannot use: the 功能可用性表's reason.
        const key = result.message_key;
        if (TIMED_REFUSALS[key]) timedMessage(t(key), 3);
        else void message(t("Message.title"), messages[key] ?? (isUnavailableRefusal(key) ? product(key.slice("product.".length)) : contributionText(key)), "warning");
      }
      return result;
    } catch (e) {
      // Tuning refusals carry a Java message key (`EngineThreadPolicy.*`), not display text.
      const text = command.type === "Tuning" ? errorText(e, tuningText) : errorText(e);
      // Only the command kind: arguments may hold credentials (ikatago scan, proxy settings).
      const op = "op" in command ? `.${"type" in command.op ? command.op.type : command.op.op}` : "";
      console.error("command failed", `${command.type}${op}`);
      await message(t("Message.title"), text, "error");
      return null;
    }
  });
  if (capture && historyWait) {
    historyWait.capture = next;
    // Later workbench commands still wait for both, including the original export.
    queue = Promise.all([queue, next]);
  } else {
    if (command.type === "ExportDiagnostics" || command.type === "ClearDiagnosticHistory") {
      historyWait = { capture: historyWait?.capture ?? queue, last: next };
      void next.finally(() => {
        if (historyWait?.last === next) historyWait = undefined;
      });
    }
    queue = next;
  }
  return next;
}

export function navigate(nav: Navigation): void {
  run({ type: "Navigate", nav });
}

/** "从剪贴板粘贴棋谱" into `record`, the one shown when the user asked for it: confirm before
 *  replacing a record that has content (LizzieFrame.pasteSgf). The answer goes to it too (during
 *  死活分析 the question is about the record set aside, and the session goes on until it is
 *  answered). A record or problem opened meanwhile is left alone. */
export async function pasteRecord(record: number | null = shownRecord()): Promise<void> {
  const r = await run({ type: "PasteRecord", confirmed: false }, record);
  if (r?.type !== "NeedsConfirmation") return;
  if (await confirm(t("LizzieFrame.pasteSgfReplaceTitle"), t("LizzieFrame.pasteSgfReplaceMessage"))) {
    await run({ type: "PasteRecord", confirmed: true }, record);
  }
}

/** GameInfo.getSaveFileName: "<black>_Vs_<white>", or GameInfo.untitled when both are empty. */
export function saveFileName(): string {
  const info = state.view?.document.info;
  return !info || (info.black === "" && info.white === "") ? t("GameInfo.untitled") : `${info.black}_Vs_${info.white}`;
}

/** The chooser's default name (SgfSaveCoordinator.chooseAndSave): the save file name, then
 *  "_yyyyMMddHHmmss". */
function suggestedSaveName(): string {
  const name = saveFileName();
  return name === "" ? saveStamp() : `${name}_${saveStamp()}`;
}

/** The time a chooser's default file name ends with: "yyyyMMddHHmmss". */
export function saveStamp(): string {
  const d = new Date();
  const p = (n: number) => String(n).padStart(2, "0");
  return `${d.getFullYear()}${p(d.getMonth() + 1)}${p(d.getDate())}${p(d.getHours())}${p(d.getMinutes())}${p(d.getSeconds())}`;
}

/** The prompts a save of `record` may need before it starts. */
async function followSave(r: CommandResult | null, record: number | null): Promise<void> {
  if (r?.type === "NeedsReplaceConfirmation") {
    // LizzieFrame.saveOriFile: the question, the notice and "不再提示"; Cancel is the default.
    const body = document.createElement("div");
    const line = (text: string) => {
      const el = document.createElement("div");
      el.textContent = text;
      body.append(el);
    };
    line(`${t("LizzieFrame.ifReplaceFile")}${r.file_name}" ?`);
    line(t("LizzieFrame.replaceFileNotice"));
    const label = document.createElement("label");
    const box = document.createElement("input");
    box.type = "checkbox";
    label.append(box, ` ${t("LizzieFrame.noNoticeAgain")}`);
    body.append(label);
    const ok = await ask(t("LizzieFrame.replaceFileTitle"), body, t("LizzieFrame.confirm"), t("LizzieFrame.cancel"), true);
    // The check box takes effect whether or not the file is replaced.
    if (box.checked) await run({ type: "SetReplaceFileHint", enabled: false });
    if (ok) await followSave(await run({ type: "SaveRecord", confirmed: r.document, suggested_name: suggestedSaveName() }, record), record);
  } else if (r?.type === "NeedsOverwriteConfirmation") {
    if (await confirm(t("LizzieFrame.warning"), t("LizzieFrame.prompt.sgfExists"))) await run({ type: "SaveRecordTo", path: r.path }, record);
  }
}

/** "保存(Ctrl+S)" (LizzieFrame.saveOriFile). A record without a file of its own, or read from a
 *  GIB file, is saved through the chooser (Workbench::save_plan). */
export async function saveRecord(): Promise<void> {
  const path = state.view?.document.path;
  if (!path || path.toLowerCase().endsWith(".gib")) nativeDialog();
  const record = shownRecord();
  await followSave(await run({ type: "SaveRecord", confirmed: null, suggested_name: suggestedSaveName() }, record), record);
}

/** "另存为(S)" (LizzieFrame.saveFile(false)). */
export async function saveRecordAs(): Promise<void> {
  const record = shownRecord();
  await followSave(await run({ type: "ChooseAndSaveRecord", suggested_name: suggestedSaveName() }, record), record);
}

/** Words of the win-rate summaries SGFParser.formatComment writes into exported comments. */
function commentLabels(): CommentLabels {
  return {
    black: t("SGFParse.black"),
    white: t("SGFParse.white"),
    winrate: t("SGFParse.winrate"),
    lead: t("SGFParse.leadJustScore"),
    lead_with_komi: t("SGFParse.leadWithKomi"),
    stdev: t("SGFParse.stdev"),
    playouts: t("SGFParse.playouts"),
    komi: t("SGFParse.komi"),
    pda: t("SGFParse.pda"),
    wrn: t("SGFParse.wrn"),
  };
}

/** 更多保存 > 保存纯净棋谱 (Ctrl+Shift+S) / 保存纯净棋谱(带评论) / 保存纯净分支 (Ctrl+Alt+S): the save
 *  chooser like "另存为"; the end arrives as the view's save outcome. */
export async function exportRecord(kind: ExportKind): Promise<void> {
  const record = shownRecord();
  const r = await run({ type: "ExportRecord", kind, suggested_name: suggestedSaveName(), labels: commentLabels() }, record);
  if (r?.type === "NeedsExportOverwriteConfirmation" && await confirm(t("LizzieFrame.warning"), t("LizzieFrame.prompt.sgfExists"))) {
    await run({ type: "ExportRecordTo", kind: r.kind, path: r.path, labels: commentLabels() }, record);
  }
}

/** "复制棋谱到剪贴板(Ctrl+C)" (LizzieFrame.copySgf). */
export function copyRecord(): void {
  void run({ type: "CopyRecord" });
}

/** A Java entry whose capability has not been migrated yet. */
export function unavailable(): void {
  message(APP_TITLE, product("unavailable"));
}

/** Java LizzieFrame.updateTitle without an engine: DEFAULT_TITLE, then the players with the result
 *  ("[黑] X vs [白] Y (结果:B+R)") and the file.
 *  While 试下 is on the title is LizzieFrame.tryTitle only (tryPlay sets it; updateTitle returns). */
export function windowTitle(version: string): string {
  const v = state.view;
  if (v?.editing.trying) return t("LizzieFrame.tryTitle");
  let title = `${APP_TITLE} ${version} `;
  if (!v) return title;
  const info = v.document.info;
  if (v.document.format !== null) title += `- ${players(info.black, info.white, info.result, titleWords())}`;
  // A record loaded from a 存档与读档 slot has no file of its own; Java shows the slot's file name.
  const fileName = v.document.file_name ?? v.document.origin_name;
  if (fileName) title += ` - ${fileName}`;
  return title;
}

/** The interface words of the title's players and result (LizzieFrame.setPlayers / setResult). */
export function titleWords(): PlayerWords {
  return { black: t("Menu.Black"), white: t("Menu.White"), result: t("LizzieFrame.result") };
}
