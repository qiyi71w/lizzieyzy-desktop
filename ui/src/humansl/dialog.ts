// AI 陪练 setup (NewHumanSlGameDialog.java, with CoachSetupForm's opponents and AI 思考时间) as
// grouped rows: the subtitle, then 训练方式 / 对手棋力 / 执棋 / AI 思考时间 / 从当前局面开始, the 让子 /
// 贴目 group behind 更多设置, the status row and the download and preparation panel; the footer
// holds 更多设置, 开始对局 and 取消. The dialog holds the draft only: the core owns the opponents,
// the session and saves the settings once a game started; the model download is a resource job.
import { registerViewHandler, run, state } from "../app";
import type { HumanSlNotice, HumanSlStartupStage, HumanSlTrainingSettings, Pace, ResourceOutcome, TrainingMode } from "../contract/generated";
import { icon } from "../design/icons";
import { footer, groupTitle, row, segmented, switchRow } from "../engine/controls";
import { diagnosisText } from "../engine/diagnosis";
import { ask, closeBox, openModalLayer } from "../dialogs";
import { format, product, registerProduct, t } from "../i18n";
import { messageText } from "../errorText";
import { openEngineSettings, resourceCommand, resourceView, type EngineSettingsPage } from "../setup/dialog";
import { javaFormat, resourceText } from "../setup/setupText";
import { openRankTable } from "./rankTable";
import { humanSlSession, humanSlUi, humanSlUiChanged, levelDetail, levelFox, levelKataGo } from "./state";
import { locateControl } from "../search/highlight";
import "./humansl.css";

registerProduct({
  ZhCn: { humanSlStartFailedEngine: "{0}请检查 HumanSL 模型文件和分析引擎设置，然后重试。" },
  ZhTw: { humanSlStartFailedEngine: "{0}請檢查 HumanSL 模型檔案和分析引擎設定，然後重試。" },
  EnUs: { humanSlStartFailedEngine: "{0} Check the HumanSL model file and the analysis engine settings, then try again." },
  JaJp: { humanSlStartFailedEngine: "{0}HumanSL モデル ファイルと分析エンジンの設定を確認してから、もう一度お試しください。" },
  KoKr: { humanSlStartFailedEngine: "{0} HumanSL 모델 파일과 분석 엔진 설정을 확인한 뒤 다시 시도하세요." },
  ThTh: { humanSlStartFailedEngine: "{0} โปรดตรวจสอบไฟล์โมเดล HumanSL และการตั้งค่าเอนจินการวิเคราะห์ แล้วลองอีกครั้ง" },
});

/** 训练方式 by its index: TrainingMode.CHOICES. */
const MODES: readonly TrainingMode[] = ["LiveFeedback", "PostGameReview", "LiveAnalysis"];
/** AI 思考时间 by its index: 自然, 快, 慢. */
const PACES: readonly Pace[] = ["Natural", "Fast", "Slow"];
const COLORS = ["Random", "Black", "White"] as const;

function el<K extends keyof HTMLElementTagNameMap>(tag: K, cls = "", text = ""): HTMLElementTagNameMap[K] {
  const e = document.createElement(tag);
  if (cls) e.className = cls;
  if (text) e.textContent = text;
  return e;
}

function keyed<T extends HTMLElement>(e: T, name: string): T {
  e.dataset.key = `humansl.dialog.${name}`;
  return e;
}

function button(name: string, text: string, onClick: () => void): HTMLButtonElement {
  const b = keyed(el("button", "", text), name);
  b.type = "button";
  b.onclick = onClick;
  return b;
}

function select(name: string, options: string[]): HTMLSelectElement {
  const s = keyed(el("select"), name);
  for (const text of options) s.append(el("option", "", text));
  return s;
}

/** Two to four exclusive choices as a segmented control, valued by their index. */
function choice(name: string, texts: string[], index: number) {
  const s = segmented(`humansl-${name}`, texts.map((text, k): [string, string] => [String(k), text]), String(index));
  keyed(s.el, name);
  return s;
}

/** updateEngineStartupStage's texts. */
function stageText(stage: HumanSlStartupStage | null): string {
  switch (stage) {
    case "LoadingModels": return t("HumanSlTraining.preparing.loading");
    case "OptimizingGpu": return t("HumanSlTraining.preparing.optimizing");
    case "CacheReady": return t("HumanSlTraining.preparing.cacheReady");
    case "Ready": return t("HumanSlTraining.preparing.ready");
    default: return t("HumanSlTraining.preparing");
  }
}

/** formatMegabytes. */
function megabytes(bytes: number): string {
  return `${(Math.max(0, bytes) / 1024 / 1024).toFixed(1)} MB`;
}

/** StartFailed reasons; literal t() calls keep the keys in the Java string extraction. */
function failureReason(key: string): string {
  const texts: Record<string, string> = {
    "HumanSlGame.error.noEngine": t("HumanSlGame.error.noEngine"),
    "HumanSlGame.error.tensorRtCompanionMissing": t("HumanSlGame.error.tensorRtCompanionMissing"),
    "HumanSlGame.error.liveUrlSgfActive": t("HumanSlGame.error.liveUrlSgfActive"),
    "HumanSlTraining.preparing.failedDetail": t("HumanSlTraining.preparing.failedDetail"),
    "AnalysisEngineCommandHelper.noEngineSelected": t("AnalysisEngineCommandHelper.noEngineSelected"),
    "AnalysisEngineCommandHelper.noAnalysisConfig": t("AnalysisEngineCommandHelper.noAnalysisConfig"),
    "AnalysisEngineCommandHelper.noWeight": t("AnalysisEngineCommandHelper.noWeight"),
  };
  return texts[key] ?? t(key);
}

/** The parts AI 陪练 cannot start without (AnalysisEngineCommandHelper.missingPart), by their
 *  message key, and the page of 引擎设置 that provides each: the weight is downloaded on its own
 *  page, the engine and its analysis config are set up from the overview. */
const MISSING_PARTS = new Map<string, EngineSettingsPage>([
  ["AnalysisEngineCommandHelper.noEngineSelected", "overview"],
  ["AnalysisEngineCommandHelper.noAnalysisConfig", "overview"],
  ["AnalysisEngineCommandHelper.noWeight", "weights"],
]);

/** A start failure as the dialog shows it: one sentence in the interface language (Java's
 *  HumanSlGame.error.startFailed) and the core's detail, folded behind 查看详情. The detail is the
 *  engine's last output lines and the failure; a failure that is a core message (a settings write
 *  that failed: its key, then the system's cause) is the cause instead, shown with the system's
 *  cause as its text says ("the problem below"), and the engine's lines stay behind 查看详情. A
 *  start refused with an explanation (a packaged engine too new for this macOS) is that cause. */
interface StartFailure {
  text: string;
  detail: string;
}

function startFailure(n: Extract<HumanSlNotice, { type: "StartFailed" }>): StartFailure {
  if (n.diagnosis) return { text: javaFormat(t("HumanSlGame.error.startFailed"), diagnosisText(n.diagnosis)), detail: "" };
  // A missing part is said as Java says it (showInlineError(detail)): its sentence alone.
  if (MISSING_PARTS.has(n.reason)) return { text: failureReason(n.reason), detail: "" };
  const reason = javaFormat(t("HumanSlGame.error.startFailed"), failureReason(n.reason));
  if (!n.detail) return { text: reason, detail: "" };
  const lines = n.detail.split("\n");
  const core = lines.findIndex((line) => messageText(line, () => "") !== "");
  if (core < 0) return { text: product("humanSlStartFailedEngine", reason), detail: n.detail };
  return {
    text: javaFormat(t("HumanSlGame.error.startFailed"), messageText(lines.slice(core).join("\n"))),
    detail: lines.slice(0, core).join("\n"),
  };
}

/** The start failure as a message's body (a notice outside the dialog): the sentence, then the
 *  detail folded behind 查看详情 as in the dialog. */
export function startFailedBody(n: Extract<HumanSlNotice, { type: "StartFailed" }>): HTMLElement {
  const f = startFailure(n);
  const body = el("div", "", f.text);
  if (f.detail) {
    const detail = keyed(el("details", "hs-failure-detail"), "noticeDetail");
    detail.append(el("summary", "", t("EngineFailedMessage.details")), el("pre", "", f.detail));
    body.append(detail);
  }
  return body;
}

/** failing: a start failed and the companion is still being stopped; cleanup: that stop could not
 *  restore the foreground engine and waits for 重试清理 (postCleanupRecoveryPending). */
type Phase = "idle" | "downloading" | "starting" | "preparing" | "failing" | "cleanup";

interface Dialog {
  update(): void;
  notice(n: HumanSlNotice): boolean;
  outcome(o: ResourceOutcome): void;
  focus(): void;
}

let current: Dialog | null = null;

export function humanSlDialogOpen(): boolean {
  return current !== null;
}

/** startHumanSlGameDialogReserved's dialog; an open one comes to the front instead. Function
 *  search's 训练方式 opens it with the focus and the gold line on that choice. */
export function openHumanSlDialog(locateMode = false): void {
  if (current) {
    current.focus();
    return;
  }
  const view = state.view;
  if (!view) return;
  const saved = view.settings.human_sl;
  const previous = document.activeElement as HTMLElement | null;

  let phase: Phase = "idle";
  let downloadTask: number | null = null;
  /** pauseDownload (true) or cancelDownload (false) requested the stop. */
  let pausing = false;
  let paused = false;
  let statusText = "";
  let statusError = false;
  let downloadSeen = false;
  let preparingBase = { secs: 0, at: performance.now() };
  let elapsedTimer: number | undefined;
  /** A TensorRT start failure offers 一键设置's repair on the start button (pendingTensorRtRepairContext). */
  let repair = false;
  /** The start failure: the inline error with its detail, shown again once a pending cleanup
   *  succeeded. */
  let failure: StartFailure | null = null;
  /** A start that lacked a part: the page of 一键设置 its link opens. */
  let missingPart: EngineSettingsPage | null = null;
  /** Closes the open rank table without a choice, else null. */
  let closeRankTable: (() => void) | null = null;

  // ---------------------------------------------------------------- controls
  const overlay = el("div", "modal");
  const box = el("div", "modal-box humansl-dialog");
  box.setAttribute("role", "dialog");
  box.setAttribute("aria-modal", "true");
  box.setAttribute("aria-label", t("HumanSlTraining.title"));
  box.tabIndex = -1;
  const root = el("div", "hs-setup");
  // restoreLastStartedSettings: the draft starts from the last started game.
  const s = saved.training;

  let more = saved.advanced_visible;
  // 更多设置 opens and closes the group below; its arrow shows which.
  const moreIcon = el("span", "hs-more-icon");
  const moreButton = button("more", "", () => {
    more = !more;
    render();
    if (more) advanced.scrollIntoView({ block: "nearest" });
  });
  moreButton.classList.add("hs-more");
  moreButton.append(el("span", "", t("HumanSlTraining.more")), moreIcon);

  // TrainingMode.CHOICES, 边下边提醒 first; each with its description below (CoachSetupForm.description).
  const mode = choice("mode", [t("HumanSlTraining.mode.feedback"), t("HumanSlTraining.mode.review"), t("HumanSlTraining.mode.live")], Math.max(0, MODES.indexOf(s.mode)));
  // 对手棋力: the 31 opponents, weakest first, each by its Fox / Tygem rank and KataGo level, from
  // the catalogue of the last full view.
  const levels = state.humanSlLevels;
  const level = select("level", levels.map((l) => `${levelFox(l)}, KataGo ${levelKataGo(l)}`));
  level.id = "hs-level";
  level.selectedIndex = Math.max(0, levels.findIndex((l) => l.level === s.level));
  // CoachLevelText.detail beside the level, and 等级对照表 (CoachRankTable.Link) after it.
  const levelNote = keyed(el("span", "hs-level-detail"), "levelDetail");
  levelNote.id = "hs-level-detail";
  const rankTableLink = button("rankTable", t("HumanSlTraining.rankTable"), openTable);
  rankTableLink.classList.add("ds-link");
  rankTableLink.title = t("HumanSlTraining.rankTable.tip");
  rankTableLink.setAttribute("aria-description", t("HumanSlTraining.rankTable.tip"));
  rankTableLink.setAttribute("aria-haspopup", "dialog");
  const color = choice("color", [t("HumanSlTraining.color.random"), t("HumanSlTraining.color.black"), t("HumanSlTraining.color.white")], Math.max(0, COLORS.indexOf(s.playerColor)));
  const pace = choice("pace", [t("HumanSlTraining.pace.natural"), t("HumanSlTraining.pace.fast"), t("HumanSlTraining.pace.slow")], Math.max(0, PACES.indexOf(s.pace)));
  const startIcon = icon("spark");
  const startLabel = el("span");
  const startButton = button("start", "", () => void primaryAction());
  startButton.classList.add("hs-start");
  startButton.append(startIcon, startLabel);

  const modelStatus = keyed(el("span", "hs-model-status"), "modelStatus");
  const status = keyed(el("span", "hs-status"), "status");
  status.setAttribute("role", "status");
  status.setAttribute("aria-live", "polite");
  const summary = el("div", "hs-summary");
  // A missing part's sentence is followed by the way to 一键设置 (AnalysisEngineCommandHelper's
  // messages name it), which opens the page that provides that part.
  const setupLink = button("autoSetup", t("AutoSetup.title"), () => void openSetup());
  setupLink.classList.add("ds-link");
  summary.append(modelStatus, status, setupLink);
  // The failure's detail (the engine's output) below the inline error: folded, selectable.
  const failureDetail = keyed(el("details", "hs-failure-detail"), "failureDetail");
  const failureDetailText = el("pre");
  failureDetail.append(el("summary", "", t("EngineFailedMessage.details")), failureDetailText);

  const handicap = select("handicap", Array.from({ length: 10 }, (_, k) => String(k)));
  handicap.selectedIndex = s.handicap;
  // The komi is no choice (CoachSetupForm): the even-game komi of the rules KataGo plays, 0.5
  // with a handicap.
  const komi = keyed(el("span", "hs-komi"), "komi");

  const progress = keyed(el("div", "hs-progress"), "progress");
  const progressFill = el("div", "hs-progress-fill");
  progress.append(progressFill);
  const progressText = el("span", "hs-progress-text");
  const pauseButton = button("pause", t("HumanSlTraining.download.pause"), () => void stopDownload(true));
  const cancelDownloadButton = button("downloadCancel", t("HumanSlTraining.download.cancel"), () => void stopDownload(false));
  const downloadPanel = el("div", "hs-download");
  downloadPanel.append(progress, progressText, pauseButton, cancelDownloadButton);

  // The training's rows; 训练方式's description is the chosen mode's, AI 思考时间's the chosen
  // pace's hint (CoachSetupForm paceHint): it sets the pace, not the strength.
  const form = el("div");
  const modeRow = row(form, t("HumanSlTraining.mode"), modeHintText(), mode.el);
  const modeHint = modeRow.querySelector<HTMLElement>(".ds-row-sub")!;
  const levelRow = row(form, t("HumanSlTraining.strength"), levelDetail(levels[level.selectedIndex]), level) as HTMLLabelElement;
  // The row stays the select's label; the link inside it is a control of its own, and the select
  // is described by the detail alone.
  levelRow.htmlFor = level.id;
  levelRow.querySelector<HTMLElement>(".ds-row-sub")!.replaceChildren(levelNote, rankTableLink);
  level.setAttribute("aria-describedby", levelNote.id);
  const colorRow = row(form, t("HumanSlTraining.color"), t("HumanSlTraining.handicap.note"), color.el);
  // With a handicap the colour is Black; while 更多设置 is closed, the colour row says why.
  const colorNote = colorRow.querySelector<HTMLElement>(".ds-row-sub")!;
  const paceRow = row(form, t("HumanSlTraining.pace"), paceHintText(), pace.el);
  const paceHint = paceRow.querySelector<HTMLElement>(".ds-row-sub")!;
  const fromCurrent = keyed(switchRow(form, t("HumanSlTraining.fromCurrent"), "", false).input, "fromCurrent");
  const advanced = el("div");
  groupTitle(advanced, t("HumanSlTraining.more"));
  row(advanced, t("HumanSlTraining.handicap"), t("HumanSlTraining.handicap.note"), handicap);
  row(advanced, t("HumanSlTraining.komi"), t("HumanSlTraining.komi.note"), komi);

  root.append(el("p", "hs-subtitle", t("HumanSlTraining.subtitle")), form, advanced, summary, failureDetail, downloadPanel);
  const caption = el("span");
  caption.append(icon("spark"), t("HumanSlTraining.title"));
  const title = el("div", "modal-title hs-title");
  title.append(caption, keyed(closeBox(() => void closeDialog()), "closeBox"));
  box.append(title, root);
  footer(box, { start: [moreButton], primary: startButton, cancel: button("close", t("HumanSlTraining.close"), () => void closeDialog()) });
  overlay.append(box);

  /** CoachSetupForm.description. */
  function modeHintText(): string {
    switch (MODES[Number(mode.value())]) {
      case "LiveAnalysis": return t("HumanSlTraining.mode.live.desc");
      case "PostGameReview": return t("HumanSlTraining.mode.review.desc");
      default: return t("HumanSlTraining.mode.feedback.desc");
    }
  }

  /** CoachSetupForm.paceHint. */
  function paceHintText(): string {
    switch (PACES[Number(pace.value())]) {
      case "Fast": return t("HumanSlTraining.pace.fast.hint");
      case "Slow": return t("HumanSlTraining.pace.slow.hint");
      default: return t("HumanSlTraining.pace.natural.hint");
    }
  }

  level.addEventListener("change", edited);
  for (const r of [...mode.inputs, ...pace.inputs, ...color.inputs]) r.addEventListener("change", edited);
  // updateMoreControls: with a handicap the player takes Black.
  handicap.addEventListener("change", () => {
    if (handicap.selectedIndex > 0) color.inputs[COLORS.indexOf("Black")].checked = true;
    edited();
  });

  /** A form change clears an inline error (updateTrainingSummary). */
  function edited(): void {
    if (phase === "idle") {
      statusText = "";
      statusError = false;
    }
    render();
  }

  /** CoachSetupForm.config. */
  function settings(): HumanSlTrainingSettings {
    return {
      mode: MODES[Number(mode.value())] ?? "LiveFeedback",
      level: levels[level.selectedIndex]?.level ?? s.level,
      playerColor: COLORS[Number(color.value())] ?? "Random",
      pace: PACES[Number(pace.value())] ?? "Natural",
      handicap: handicap.selectedIndex,
    };
  }

  function canStartFromCurrent(): boolean {
    return (state.view?.position.move_number ?? 0) > 0;
  }

  function modelInstalled(): boolean {
    return state.view?.settings.human_sl.model.status === "Installed";
  }

  function elapsedSeconds(): number {
    return preparingBase.secs + Math.floor((performance.now() - preparingBase.at) / 1000);
  }

  function setPhase(next: Phase): void {
    phase = next;
    humanSlUi.dialogOwnsSession = next === "starting" || next === "preparing" || next === "failing" || next === "cleanup";
    const downloading = next === "downloading";
    if (humanSlUi.downloading !== downloading) {
      humanSlUi.downloading = downloading;
      humanSlUiChanged();
    }
    const preparing = next === "starting" || next === "preparing";
    if (preparing && elapsedTimer === undefined) elapsedTimer = window.setInterval(render, 1000);
    if (!preparing && elapsedTimer !== undefined) {
      window.clearInterval(elapsedTimer);
      elapsedTimer = undefined;
    }
  }

  function render(): void {
    const enabled = phase === "idle";
    const preparing = phase === "starting" || phase === "preparing";
    // setFormEnabled.
    const choices = [...mode.inputs, ...color.inputs, ...pace.inputs];
    for (const control of [...choices, level, moreButton, handicap]) control.disabled = !enabled;
    // With a handicap the colour is fixed: Black (CoachSetupForm.updateMoreControls).
    const handicapped = handicap.selectedIndex > 0;
    if (handicapped) for (const r of color.inputs) r.disabled = true;
    colorNote.hidden = !handicapped || more;
    const komiValue = handicapped ? state.view?.settings.human_sl.handicap_komi : state.view?.settings.human_sl.even_komi;
    komi.textContent = komiValue === undefined ? "" : String(komiValue);
    fromCurrent.disabled = !enabled || !canStartFromCurrent();
    if (!canStartFromCurrent()) fromCurrent.checked = false;
    moreButton.setAttribute("aria-expanded", String(more));
    moreIcon.replaceChildren(icon(more ? "chevron-up" : "chevron-down"));
    modeHint.textContent = modeHintText();
    paceHint.textContent = paceHintText();
    // The detail follows the level; written only when it changes, like every text a view update
    // renders.
    const detail = levels[level.selectedIndex] ? levelDetail(levels[level.selectedIndex]) : "";
    if (levelNote.textContent !== detail) levelNote.textContent = detail;
    rankTableLink.disabled = !enabled;
    advanced.hidden = !more;
    const installed = modelInstalled();
    modelStatus.textContent = installed ? t("HumanSlTraining.model.ready") : t("HumanSlTraining.model.missing");
    // The start button: 重试清理 (styleDanger) while cleanup is pending, the TensorRT repair after
    // such a failure (presentPreparationFailure), else 开始训练 / 下载并开始 / 继续下载并开始.
    const cleanup = phase === "cleanup";
    startButton.disabled = cleanup ? humanSlSession()?.phase !== "CleanupPending" : !enabled;
    startButton.classList.toggle("danger", cleanup);
    startButton.classList.toggle("primary", !cleanup);
    startIcon.toggleAttribute("hidden", cleanup || repair);
    // Every view update renders the dialog, several times a second while the engine analyses.
    // Replacing the label's text node between the press and the release of 开始对局 cancels that
    // click, so the label changes only with its text.
    const startText = cleanup ? t("HumanSlTraining.retryCleanup")
      : repair ? t("EngineFailedMessage.openTensorRtRepair")
      : paused ? t("HumanSlTraining.download.resume")
      : installed ? t("HumanSlTraining.start") : t("HumanSlTraining.downloadAndStart");
    if (startLabel.textContent !== startText) startLabel.textContent = startText;
    if (repair && !cleanup) {
      startButton.setAttribute("aria-label", t("EngineFailedMessage.openTensorRtRepairAccessibleName"));
      startButton.setAttribute("aria-description", t("EngineFailedMessage.openTensorRtRepairAccessibleDescription"));
    } else {
      startButton.removeAttribute("aria-label");
      startButton.removeAttribute("aria-description");
    }
    // The download panel serves the download (with 暂停 / 取消) and the startup (bar only).
    downloadPanel.hidden = !(phase === "downloading" || preparing);
    pauseButton.hidden = cancelDownloadButton.hidden = phase !== "downloading";
    let text = statusText;
    if (preparing) {
      const session = humanSlSession();
      text = stageText(phase === "preparing" ? session?.stage ?? null : null);
      progress.classList.add("indeterminate");
      progressFill.style.width = "";
      progressText.textContent = format(t("HumanSlTraining.preparing.elapsed"), elapsedSeconds());
    } else if (phase === "downloading") {
      const task = resourceView()?.task;
      if (task && task.id === downloadTask) {
        downloadSeen = true;
        text = t("HumanSlTraining.download.running");
        // updateDownloadProgress.
        const bytes = Number(task.bytes);
        const total = task.total === null ? 0 : Number(task.total);
        progress.classList.toggle("indeterminate", total <= 0);
        progressFill.style.width = total > 0 ? `${Math.min(100, (bytes * 100) / total)}%` : "";
        progressText.textContent = total > 0 ? `${Math.floor((bytes * 100) / total)}%  ${megabytes(bytes)} / ${megabytes(total)}` : megabytes(bytes);
        pauseButton.disabled = cancelDownloadButton.disabled = !task.cancellable;
      } else if (!downloadSeen) {
        text = t("HumanSlTraining.download.starting");
        progress.classList.remove("indeterminate");
        progressFill.style.width = "0%";
        progressText.textContent = "0%";
      }
    }
    if (status.textContent !== text) status.textContent = text;
    status.classList.toggle("error", statusError && (phase === "idle" || phase === "failing" || phase === "cleanup"));
    failureDetail.hidden = !failure?.detail || text !== failure.text;
    setupLink.hidden = !(missingPart && phase === "idle" && failure && text === failure.text);
    // Java's ESC binding is on the dialog's root pane: a control disabled while it had the focus
    // (开始训练 during a start) must not leave the keyboard outside the modal dialog. The rank
    // table above it keeps the focus while it is open.
    if (box.isConnected && !closeRankTable && !box.contains(document.activeElement)) box.focus();
  }

  // ---------------------------------------------------------------- actions
  /** onPrimaryAction: a missing model is downloaded first. */
  async function primaryAction(): Promise<void> {
    // 重试清理: the session's exit runs again.
    if (phase === "cleanup") {
      if (humanSlSession()?.phase === "CleanupPending") await run({ type: "HumanSl", op: { type: "Finish" } });
      return;
    }
    if (phase !== "idle") return;
    // openPendingTensorRtRepair: 一键设置 at its TensorRT section. Its window is not modal, so this
    // dialog closes first instead of staying above it.
    if (repair) {
      repair = false;
      dispose();
      await openEngineSettings("acceleration");
      return;
    }
    if (!modelInstalled()) {
      await startDownload();
      return;
    }
    await startGame();
  }

  /** CoachRankTable.show: the table over this dialog; a chosen row becomes the opponent. */
  function openTable(): void {
    if (phase !== "idle" || closeRankTable) return;
    closeRankTable = openRankTable(
      levels,
      settings().level,
      (picked) => {
        level.selectedIndex = Math.max(0, levels.findIndex((l) => l.level === picked));
        edited();
      },
      () => {
        closeRankTable = null;
        rankTableLink.focus();
      },
    );
  }

  /** The link after a missing part: 一键设置 at the page that provides it. Its window is not
   *  modal, so this dialog closes first, as for the TensorRT repair. */
  async function openSetup(): Promise<void> {
    const card = missingPart;
    if (!card || phase !== "idle") return;
    dispose();
    await openEngineSettings(card);
  }

  /** startConfiguredGame: the core prepares the companion and reports the stages. A running batch
   *  analysis is stopped first once the user agrees (`stopBatch`). */
  async function startGame(stopBatch = false): Promise<void> {
    statusText = "";
    statusError = false;
    repair = false;
    failure = null;
    missingPart = null;
    preparingBase = { secs: 0, at: performance.now() };
    setPhase("starting");
    render();
    const result = await run({
      type: "HumanSl",
      op: {
        type: "Start",
        settings: settings(),
        from_current: fromCurrent.checked && canStartFromCurrent(),
        advanced_visible: more,
        stop_batch: stopBatch,
      },
    });
    if (current !== dialog) return;
    if (result?.type === "NeedsBatchStop") {
      const body = document.createElement("div");
      body.textContent = product("humanSlStopBatch");
      const stop = await ask(t("Menu.aiCoach"), body, product("humanSlStopBatchOk"), product("cancel"), true);
      if (current !== dialog) return;
      if (stop) return startGame(true);
      setPhase("idle");
      render();
      return;
    }
    if (!result || result.type === "Refused") {
      setPhase("idle");
      render();
    }
  }

  /** startModelDownload. */
  async function startDownload(): Promise<void> {
    paused = false;
    pausing = false;
    downloadSeen = false;
    statusText = "";
    statusError = false;
    downloadTask = null;
    setPhase("downloading");
    render();
    const result = await resourceCommand({ type: "Download", item: { type: "HumanSlModel" } });
    if (current !== dialog) return;
    if (result?.type === "Started") {
      downloadTask = result.task;
      render();
    } else if (result?.type === "Done") {
      setPhase("idle");
      await startGame();
    } else {
      setPhase("idle");
      render();
    }
  }

  /** pauseDownload / cancelDownload: both cancel the job; a pause offers 继续下载并开始. */
  async function stopDownload(pause: boolean): Promise<void> {
    if (phase !== "downloading" || downloadTask === null) return;
    pausing = pause;
    await resourceCommand({ type: "CancelTask", task: downloadTask });
  }

  /** handleDownloadStopped. */
  function downloadStopped(o: ResourceOutcome): void {
    downloadTask = null;
    setPhase("idle");
    if (o.status === "cancelled" && pausing) {
      paused = true;
      statusText = t("HumanSlTraining.download.paused");
    } else if (o.status === "cancelled") {
      statusText = t("HumanSlTraining.download.cancelled");
    } else {
      const reason = resourceText(o.messageKey);
      statusText = format(t("HumanSlTraining.download.failed"), o.detail ? `${reason} ${o.detail}` : reason);
    }
    statusError = false;
    pausing = false;
    render();
  }

  function dispose(): void {
    closeRankTable?.();
    setPhase("idle");
    closeLayer();
    current = null;
    humanSlUi.focusDialog = null;
    previous?.focus?.();
  }

  /** closeDialog: the download is cancelled, a startup stops (the core restores the foreground).
   *  While a failed startup is being cleaned up the dialog stays; with cleanup pending, closing
   *  retries it (retryRunnerCleanup / retryPostCleanupRecovery). */
  async function closeDialog(): Promise<void> {
    if (phase === "failing") return;
    if (phase === "cleanup") {
      if (humanSlSession()?.phase === "CleanupPending") await run({ type: "HumanSl", op: { type: "Finish" } });
      return;
    }
    const task = downloadTask;
    const preparing = phase === "starting" || phase === "preparing";
    dispose();
    if (task !== null) await resourceCommand({ type: "CancelTask", task });
    if (preparing || humanSlSession()?.phase === "Preparing") await run({ type: "HumanSl", op: { type: "CancelPreparation" } });
  }

  box.addEventListener("keydown", (e) => {
    e.stopPropagation();
    if (e.key === "Escape") {
      e.preventDefault();
      void closeDialog();
    } else if (e.key === "Enter" && !(e.target instanceof HTMLButtonElement) && !(e.target instanceof HTMLSelectElement) && !(e.target instanceof Element && e.target.localName === "summary")) {
      // getRootPane().setDefaultButton(startButton); 查看详情's summary folds its detail instead.
      e.preventDefault();
      if (!startButton.disabled) void primaryAction();
    }
  });

  const dialog: Dialog = {
    update() {
      const session = humanSlSession();
      if (phase === "starting" || phase === "preparing") {
        if (session?.phase === "Preparing") {
          if (phase !== "preparing" || session.preparing_secs !== preparingBase.secs) preparingBase = { secs: session.preparing_secs, at: performance.now() };
          phase = "preparing";
        } else if (session?.phase === "Playing") {
          // completeRunnerPreparation: only a game that started hides the dialog.
          dispose();
          return;
        } else if (session?.phase === "CleanupPending") setPhase("cleanup");
      } else if (phase === "failing") {
        if (!session) setPhase("idle");
        else if (session.phase === "CleanupPending") setPhase("cleanup");
      } else if (phase === "cleanup" && !session) setPhase("idle");
      render();
    },
    notice(n) {
      const ours = phase === "starting" || phase === "preparing" || phase === "failing" || phase === "cleanup";
      if (!ours) return false;
      if (n.type === "StartFailed") {
        // presentPreparationFailure: the inline error; the form stays disabled until the
        // companion is stopped (Ended), then comes back with the user's draft.
        failure = startFailure(n);
        statusText = failure.text;
        failureDetailText.textContent = failure.detail;
        failureDetail.open = false;
        statusError = true;
        repair = n.reason === "HumanSlGame.error.tensorRtCompanionMissing";
        missingPart = MISSING_PARTS.get(n.reason) ?? null;
        setPhase(humanSlSession() ? "failing" : "idle");
        render();
        return true;
      }
      if (n.type === "ExitRecoveryFailed") {
        // retainPostCleanupRecovery: 重试清理 in place of the start button, inline error.
        statusText = t("AnalysisEngine.foregroundRestoreFailed");
        statusError = true;
        repair = false;
        setPhase("cleanup");
        render();
        return true;
      }
      if (n.type === "Ended") {
        // A cleanup that finished shows the start failure again (completeFailedRunnerPreparation).
        if (phase === "cleanup" && failure) statusText = failure.text;
        setPhase("idle");
        render();
        return true;
      }
      return false;
    },
    outcome(o) {
      if (phase !== "downloading" || o.task !== downloadTask) return;
      if (o.status === "done") {
        // The core remembered the model path; the game starts with the current settings.
        downloadTask = null;
        setPhase("idle");
        void startGame();
      } else downloadStopped(o);
    },
    focus() {
      box.focus();
    },
  };

  current = dialog;
  humanSlUi.focusDialog = dialog.focus;
  const closeLayer = openModalLayer(overlay);
  // A session already preparing (the dialog opened again) shows its startup.
  if (humanSlSession()?.phase === "Preparing") setPhase("preparing");
  render();
  if (locateMode) locateControl(mode.inputs.find((input) => input.checked) ?? mode.inputs[0], modeRow);
  else startButton.focus();
}

/** The notices of the current view the dialog took (its startup's outcome), so the session's
 *  messages do not show them again. */
let taken = new Set<HumanSlNotice>();

registerViewHandler((view) => {
  taken = new Set();
  const dialog = current;
  if (!dialog) return;
  const outcome = view.resources?.lastOutcome;
  if (outcome) dialog.outcome(outcome);
  // The startup's outcome first, then the session state it leaves.
  for (const n of view.human_sl_notices) if (current?.notice(n)) taken.add(n);
  current?.update();
});

/** Whether the dialog took a session notice of the current view. */
export function dialogNotice(n: HumanSlNotice): boolean {
  return taken.has(n);
}
