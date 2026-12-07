// 开始计算 (HumanSlStrengthDialog.prepare): the game, the engine, the model download prompt, then
// the run itself. Java shows the run in a modal "HumanSL 40" progress dialog; here the 棋力评估
// dashboard that started it shows its status, bar and 取消 in place (manualRun / cancelManualRun).
// The model download is the resource job AI 陪练 uses; the preparation itself is the core's
// manual task.
import { registerViewHandler, run, shownRecord, state } from "../app";
import { dispatch, OTHER_RECORD } from "../contract/client";
import { errorText } from "../errorText";
import { diagnosisText } from "../engine/diagnosis";
import type { StrengthManualOutcome } from "../contract/generated";
import { chooseSave, message } from "../dialogs";
import { product, registerProduct, t } from "../i18n";
import { resourceCommand, resourceView } from "../setup/dialog";
import { size } from "../setup/setupText";
import { humanSlText } from "./format";

const TITLE = "HumanSL 40";

// Java's prompt (HumanSL40.downloadPrompt) says "about 99 MB"; this one names the size of the
// resource catalogue's weights, as 棋力评估's human-style page does.
registerProduct({
  ZhCn: { strengthHumanStyleDownloadPrompt: "此测评需要补充模型（约 {0}），现在下载吗？" },
  ZhTw: { strengthHumanStyleDownloadPrompt: "此評估需要補充模型（約 {0}），現在下載嗎？" },
  EnUs: { strengthHumanStyleDownloadPrompt: "This assessment needs an additional model (about {0}). Download now?" },
  JaJp: { strengthHumanStyleDownloadPrompt: "この評価には追加モデル（約 {0}）が必要です。ダウンロードしますか？" },
  KoKr: { strengthHumanStyleDownloadPrompt: "이 평가에는 추가 모델(약 {0})이 필요합니다. 지금 다운로드할까요?" },
  ThTh: { strengthHumanStyleDownloadPrompt: "การประเมินนี้ต้องใช้โมเดลเพิ่มเติม (ประมาณ {0}) ดาวน์โหลดเลยไหม?" },
});

/** 开始计算's run while it lasts. */
export interface ManualRun {
  /** download: the model job; starting: RunHumanSl sent after it; running: the core's task, whose
   *  status and progress are the strength view's. */
  phase: "download" | "starting" | "running";
  /** What the download and the start say (HumanSL40.downloading with its percentage,
   *  HumanSL40.preparing); empty while running. */
  status: string;
}

interface Active extends ManualRun {
  /** The manual run before this one; its outcome (still in the view until the new run is
   *  admitted) is not this run's result. */
  previousRun: number;
  downloadTask: number | null;
  ended: boolean;
  done: () => void;
}

let active: Active | null = null;
/** 开始计算 was pressed and its first answer is awaited: a second press waits for nothing. */
let requested = false;
let changed: () => void = () => {};

export function manualRun(): ManualRun | null {
  return active;
}

/** The dashboard's way to show each change of the run (its start, the download's progress, its end). */
export function onManualRunChange(listener: () => void): void {
  changed = listener;
}

/** 取消 (and closing the dashboard, as closing Java's dialog did): the download is cancelled, a
 *  running task too. */
export function cancelManualRun(): void {
  const a = active;
  if (!a) return;
  const was = a.phase;
  end(a);
  if (a.downloadTask !== null) void resourceCommand({ type: "CancelTask", task: a.downloadTask });
  else if (was === "running" || was === "starting") void run({ type: "Strength", op: { type: "CancelHumanSl" } });
}

function end(a: Active): void {
  if (a.ended) return;
  a.ended = true;
  a.downloadTask = null;
  if (active === a) active = null;
  changed();
  a.done();
}

/** errorText: a HumanSL40.* key as its text, any other error after HumanSL40.failed; a policy
 *  engine refused with an explanation (a packaged engine too new for this macOS) shows it there. */
function failureText(outcome: Extract<StrengthManualOutcome, { type: "Failed" }>): string {
  if (outcome.diagnosis) return `${t("HumanSL40.failed")}\n${diagnosisText(outcome.diagnosis)}`;
  return outcome.detail !== null ? `${t("HumanSL40.failed")}\n${outcome.detail}` : humanSlText(outcome.message_key);
}

/** Sends RunHumanSl for `record`, the record shown when 开始计算 was pressed (`resume`, after the
 *  model download it needed, names none: the core holds it to the game it was asked for); a
 *  refusal is shown as prepare shows it. Resolves whether the run started, or "download" when
 *  only the HumanSL model is missing. With another record open by then nothing starts. */
async function startRun(resume: boolean, record: number | null): Promise<boolean | "download"> {
  let result;
  try {
    result = await dispatch({ type: "Strength", op: { type: "RunHumanSl", resume } }, record);
  } catch (e) {
    await message(t("Message.title"), errorText(e), "error");
    return false;
  }
  if (result === OTHER_RECORD) return false;
  if (result.type !== "Refused") return true;
  const key = result.message_key;
  if (key === "HumanSL40.downloadRequired") return "download";
  // needEngine: showMessageDialog; the task's own failures (the model check, the game replaced
  // during the download) are errors; the game's snapshot throws before the dialog (warning).
  const failure = key === "HumanSL40.invalidModel" || key === "HumanSL40.gameChanged";
  if (key === "HumanSL40.needEngine") await message(t("Message.title"), t("HumanSL40.needEngine"));
  else await message(TITLE, humanSlText(key), failure ? "error" : "warning");
  return false;
}

/** The download prompt with the size the human-style page names: the strength report's (the
 *  resource catalogue's weights, formatted as the setup dialog does). */
async function downloadPrompt(): Promise<string> {
  let bytes: number | null = null;
  try {
    const result = await dispatch({ type: "Strength", op: { type: "Report" } }, null);
    if (result.type === "Strength") bytes = result.context.human_style_download;
  } catch {
    // The size is then unknown, as size() says.
  }
  return product("strengthHumanStyleDownloadPrompt", size(bytes));
}

/** Resolves once the run (or the prompt that ended it) is over. */
export async function prepareHumanSl(): Promise<void> {
  if (active || requested) return;
  requested = true;
  try {
    const previousRun = state.view?.strength.manual?.run ?? 0;
    const started = await startRun(false, shownRecord());
    if (started === true) return await track(false, previousRun);
    // JOptionPane.YES_NO_OPTION titled "HumanSL 40".
    if (started === "download" && (await chooseSave(TITLE, await downloadPrompt(), product("yes"), product("no")))) {
      await track(true, previousRun);
    }
  } finally {
    requested = false;
  }
}

/** Follows the run until it ends. Without `download` the run has started. */
function track(download: boolean, previousRun: number): Promise<void> {
  const done = Promise.withResolvers<void>();
  const a: Active = {
    phase: download ? "download" : "running",
    status: download ? t("HumanSL40.downloading") : "",
    previousRun,
    downloadTask: null,
    ended: false,
    done: done.resolve,
  };
  active = a;
  requested = false;
  changed();
  if (download) {
    void (async () => {
      const result = await resourceCommand({ type: "Download", item: { type: "HumanSlModel" } });
      if (a.ended) {
        // Cancelled before the job's receipt: DownloadSession.cancel covers a job not yet seen.
        if (result?.type === "Started") void resourceCommand({ type: "CancelTask", task: result.task });
        return;
      }
      if (result?.type === "Started") {
        a.downloadTask = result.task;
        update(a);
      } else if (result?.type === "Done") void startManual(a);
      else end(a);
    })();
  } else update(a);
  return done.promise;
}

async function startManual(a: Active): Promise<void> {
  a.phase = "starting";
  a.status = t("HumanSL40.preparing");
  a.previousRun = state.view?.strength.manual?.run ?? 0;
  changed();
  const started = await startRun(true, null);
  if (a.ended) return;
  if (started !== true) {
    end(a);
    return;
  }
  a.phase = "running";
  a.status = "";
  changed();
  update(a);
}

/** The run's next step from the view: the download's progress and end, the task's outcome. */
function update(a: Active): void {
  const view = state.view;
  if (!view || a.ended) return;
  if (a.phase === "download") {
    const outcome = view.resources?.lastOutcome;
    if (a.downloadTask !== null && outcome?.task === a.downloadTask) {
      a.downloadTask = null;
      // A failed download is reported by the resource job's own error dialog.
      if (outcome.status === "done") void startManual(a);
      else end(a);
      return;
    }
    const task = resourceView()?.task;
    if (task && task.id === a.downloadTask) {
      const bytes = Number(task.bytes);
      const total = task.total === null ? 0 : Number(task.total);
      const status = t("HumanSL40.downloading") + (total > 0 ? ` ${Math.floor((bytes * 100) / total)}%` : "");
      if (status !== a.status) {
        a.status = status;
        changed();
      }
    }
  } else if (a.phase === "running") {
    const manual = view.strength.manual;
    if (manual && manual.run !== a.previousRun && !manual.running && manual.outcome) {
      const outcome = manual.outcome;
      end(a);
      if (outcome.type === "Failed") void message(TITLE, failureText(outcome), "error");
    }
  }
}

registerViewHandler(() => {
  if (active) update(active);
});
