// KataGoAutoSetupDialog.java:1728-1835,3237-3517; Java benchmark report and actions.
import { invoke } from "@tauri-apps/api/core";
import { registerViewHandler, run, state } from "../app";
import type { TuningView, WorkbenchView } from "../contract/generated";
import { confirm, formPanel, message } from "../dialogs";
import { product, registerProduct, t } from "../i18n";
import { actions, button, footer } from "../engine/controls";
import { plainJava, tuningText } from "../engine/tuningText";
import { messageText } from "../errorText";
import { tagged, type SetupCard, type SetupContext } from "./card";
import { OutputLog } from "./benchmarkOutput";
import { resourceView, setupBusy, setupStatus } from "./dialog";
import "./performance.css";

registerProduct({
  ZhCn: { benchmarkOutput: "优化输出", benchmarkCopyOutput: "复制全部输出", benchmarkOutputCopied: "已复制全部输出", benchmarkOutputCopyFailed: "无法复制输出", benchmarkOutputOmitted: "输出过多，最早的 {0} 行未保留" },
  ZhTw: { benchmarkOutput: "最佳化輸出", benchmarkCopyOutput: "複製全部輸出", benchmarkOutputCopied: "已複製全部輸出", benchmarkOutputCopyFailed: "無法複製輸出", benchmarkOutputOmitted: "輸出過多，最早的 {0} 行未保留" },
  EnUs: { benchmarkOutput: "Optimization output", benchmarkCopyOutput: "Copy all output", benchmarkOutputCopied: "All output copied", benchmarkOutputCopyFailed: "Could not copy the output", benchmarkOutputOmitted: "Too much output: the earliest {0} lines were not kept" },
  JaJp: { benchmarkOutput: "最適化の出力", benchmarkCopyOutput: "すべての出力をコピー", benchmarkOutputCopied: "すべての出力をコピーしました", benchmarkOutputCopyFailed: "出力をコピーできませんでした", benchmarkOutputOmitted: "出力が多すぎるため、最初の {0} 行は保持されていません" },
  KoKr: { benchmarkOutput: "최적화 출력", benchmarkCopyOutput: "전체 출력 복사", benchmarkOutputCopied: "전체 출력을 복사했습니다", benchmarkOutputCopyFailed: "출력을 복사하지 못했습니다", benchmarkOutputOmitted: "출력이 너무 많아 처음 {0}줄은 보관하지 않았습니다" },
  ThTh: { benchmarkOutput: "เอาต์พุตการปรับประสิทธิภาพ", benchmarkCopyOutput: "คัดลอกเอาต์พุตทั้งหมด", benchmarkOutputCopied: "คัดลอกเอาต์พุตทั้งหมดแล้ว", benchmarkOutputCopyFailed: "คัดลอกเอาต์พุตไม่ได้", benchmarkOutputOmitted: "เอาต์พุตมากเกินไป ไม่ได้เก็บ {0} บรรทัดแรก" },
});

let latest: TuningView | null = null;
/** The current or last benchmark's output, gathered from the published parts. */
const output = new OutputLog();
export const benchmarkOutput = (): OutputLog => output;
/** What the acceptance probe reports of the output: the kept log and the 性能优化 box as shown
 *  (its text's first and last lines, scroll position, client box), null parts when not shown. */
export function benchmarkOutputReport() {
  const box = document.querySelector<HTMLElement>(".setup-performance .benchmark-output");
  // Each block of the box holds its lines joined by line breaks.
  const shown = box && box.clientHeight ? [...box.children].flatMap((el) => el.textContent!.split("\n")) : null;
  const r = box?.getBoundingClientRect();
  return {
    taskId: output.taskId, kept: output.lines.length, omitted: output.omitted, first: output.lines[0] ?? null, last: output.lines.at(-1) ?? null,
    shown: shown && box && r ? {
      lines: shown.length, first: shown[0], last: shown.at(-1), scrollTop: box.scrollTop, scrollHeight: box.scrollHeight, clientHeight: box.clientHeight,
      box: { x: r.left, y: r.top, w: r.width, h: r.height },
      omittedNote: document.querySelector<HTMLElement>(".setup-performance .benchmark-output-omitted:not([hidden])")?.textContent ?? null,
    } : null,
    footer: document.querySelector<HTMLElement>(".setup-progress:not([hidden]) .setup-progress-status")?.textContent ?? null,
  };
}
const listeners = new Set<() => void>();
export const tuningView = (): TuningView | null => latest;
export function onTuningChange(listener: () => void): () => void { listeners.add(listener); return () => { listeners.delete(listener); }; }
const seenOutcomes = new Set<string>();
let startupNotice: HTMLElement | null = null;
registerViewHandler((view) => {
  // WorkbenchView is a delta: unrelated publications must not clear the last tuning state.
  if (view.tuning) {
    latest = view.tuning;
    if (latest.output) output.apply(latest.output);
    const outcome = latest.outcome;
    if (outcome) {
      const identity = `${outcome.taskId}:${outcome.engineId}:${outcome.key}:${outcome.detail}`;
      if (!seenOutcomes.has(identity)) {
        seenOutcomes.add(identity);
        void message(t("AutoSetup.benchmarkTitle"), [tuningText(outcome.key), outcome.detail && messageText(outcome.detail)].filter(Boolean).join("\n"), outcome.success ? "info" : "warning");
      }
    }
    renderStartupNotice();
  }
  listeners.forEach((listener) => listener());
});

function renderStartupNotice(): void {
  const task = latest?.startupNotice;
  if (!task) { startupNotice?.remove(); startupNotice = null; return; }
  if (!startupNotice) { startupNotice = document.createElement("aside"); startupNotice.className = "engine-limit-notice tuning-startup-notice"; document.body.append(startupNotice); }
  startupNotice.replaceChildren(); startupNotice.setAttribute("aria-live", "polite");
  const heading = document.createElement("strong"); heading.textContent = t("AutoSetup.benchmarking");
  const description = document.createElement("p"); description.textContent = t("EngineThreadPolicy.automaticBenchmark");
  const profile = latest?.profiles.find((entry) => entry.engineId === task.engineId);
  const target = document.createElement("p"); target.textContent = [profile?.name, profile?.engine, profile?.config, profile?.model].filter(Boolean).join("\n");
  const progress = document.createElement("progress"); progress.max = 1000; progress.value = task.permille;
  // The notice is not the log: the latest lines, as many as it always showed.
  const status = document.createElement("p"); status.textContent = output.taskId === task.id ? output.lines.slice(-8).join("\n") : "";
  startupNotice.append(heading, description, target, progress, status);
  const stop = button(t("AutoSetup.stopBenchmark"), () => { void run({ type: "Tuning", op: { type: "StopBenchmark" } }); }); stop.disabled = task.cancelling; stop.dataset.key = "tuning.startup.stop";
  const dismiss = button(t("AutoSetup.close"), () => { void run({ type: "Tuning", op: { type: "DismissStartupNotice", task_id: task.id } }); }); dismiss.dataset.key = "tuning.startup.dismiss";
  actions(startupNotice, stop, dismiss);
}

const text = (tag: string, value: string, className = ""): HTMLElement => { const node = document.createElement(tag); node.textContent = value; node.className = className; return node; };
function metric(title: string, description: string, technicalName: string) {
  const element = document.createElement("section"); element.className = "benchmark-metric";
  const value = text("strong", "—", "benchmark-value"); const unit = text("span", "", "benchmark-unit");
  const technical = text("div", "", "benchmark-technical");
  element.append(text("h3", title), value, unit, technical, text("p", description));
  return { element, update(speed: number) {
    const available = Number.isFinite(speed) && speed > 0;
    value.textContent = available ? speed.toLocaleString(undefined, { maximumFractionDigits: 0 }) : "—";
    unit.textContent = available ? t("AutoSetup.benchmarkPerSecond") : "";
    technical.textContent = available ? technicalName : t("AutoSetup.benchmarkMetricUnavailable");
    technical.classList.toggle("missing", !available);
  } };
}
export function performanceCard(ctx: SetupContext): SetupCard {
  if (!latest && state.view?.tuning) latest = state.view.tuning;
  const element = document.createElement("section"); element.className = "setup-performance";
  element.append(text("h2", t("AutoSetup.benchmarkTitle")), text("p", t("AutoSetup.benchmarkSubtitle"), "benchmark-subtitle"));
  const report = document.createElement("div"); report.className = "benchmark-report";
  const notice = document.createElement("div"); notice.className = "benchmark-model-notice";
  notice.append(text("strong", t("B11SpeedNotice.title")), text("p", t("B11SpeedNotice.description")));
  const status = text("div", "", "benchmark-status"); status.setAttribute("aria-live", "polite");
  const metrics = document.createElement("div"); metrics.className = "benchmark-report-body";
  const nn = metric(t("AutoSetup.benchmarkNnSpeed"), t("AutoSetup.benchmarkNnSpeedDescription"), "nnEvals/s");
  const visits = metric(t("AutoSetup.benchmarkSearchSpeed"), t("AutoSetup.benchmarkSearchSpeedDescription"), "visits/s");
  const metadata = document.createElement("dl"); metadata.className = "benchmark-metadata";
  // The engine, configuration and model are paths: each takes the full line under its name.
  const values = ([[t("MoreEngines.column1"), false], [t("AutoSetup.localEngine"), true], [t("AutoSetup.gtpConfig"), true], [t("AutoSetup.benchmarkRecommended"), false], [t("AutoSetup.benchmarkCurrentModel"), true], [t("AutoSetup.benchmarkBackend"), false], [t("AutoSetup.benchmarkTime"), false]] as const).map(([label, path]) => {
    const name = text("dt", label), value = text("dd", "—");
    if (path) { name.classList.add("benchmark-path"); value.classList.add("benchmark-path"); }
    metadata.append(name, value); return value;
  });
  metrics.append(nn.element, visits.element, metadata);
  const details = text("p", "", "benchmark-policy"); report.append(notice, status, metrics, details);
  element.append(report, text("p", t("AutoSetup.benchmarkSpeedExplanation"), "benchmark-explanation"), text("p", t("AutoSetup.benchmarkComparisonNote"), "benchmark-comparison"));
  const taskArea = document.createElement("div"); taskArea.className = "benchmark-task";
  const progress = document.createElement("progress"); progress.max = 1000;
  // The run's output, kept whole: new lines show at the bottom while the view is there, and leave
  // the view where it is once the user has scrolled up. Lines arriving within one frame are added
  // as one block after the others, so neither earlier lines nor the scroll position and a
  // selection are laid out again; the oldest go block by block.
  const omittedNote = text("p", "", "benchmark-output-omitted");
  const lines = text("div", "", "benchmark-output"); lines.tabIndex = 0; lines.setAttribute("aria-label", product("benchmarkOutput"));
  const blockLines = new WeakMap<Element, number>();
  const block = (from: number): HTMLElement => {
    const added = output.lines.slice(from - output.omitted);
    const el = text("div", added.join("\n")); blockLines.set(el, added.length); return el;
  };
  let shown = { taskId: null as number | null, first: 0, end: 0 };
  // Read from the view itself before each change, not from scroll events: a wheel turn whose event
  // has not been delivered yet must still stop the view from following.
  let follow = true;
  let frame = 0;
  const stop = button(t("AutoSetup.stopBenchmark"), () => { void run({ type: "Tuning", op: { type: "StopBenchmark" } }); }); stop.dataset.key = "performance.stop";
  // Through the system clipboard: WebKitGTK refused the page's clipboard now and then right after
  // a click while the engine was analysing.
  const copy = button(product("benchmarkCopyOutput"), async () => {
    try { await invoke("write_clipboard_text", { text: output.lines.join("\n") }); setupStatus(product("benchmarkOutputCopied")); }
    catch { setupStatus(product("benchmarkOutputCopyFailed")); }
  }); copy.dataset.key = "performance.copyOutput";
  taskArea.append(progress, omittedNote, lines); actions(taskArea, stop, copy); element.append(taskArea);
  function paintOutput(): void {
    frame = 0;
    if (lines.clientHeight) follow = lines.scrollHeight - lines.scrollTop - lines.clientHeight < 4;
    if (output.taskId !== shown.taskId) follow = true;
    if (output.taskId !== shown.taskId || output.omitted >= shown.end || output.omitted < shown.first) {
      lines.replaceChildren(...(output.lines.length ? [block(output.omitted)] : []));
    } else {
      if (output.omitted > shown.first) {
        const height = lines.scrollHeight;
        for (let drop = output.omitted - shown.first; drop > 0;) {
          const first = lines.firstElementChild!, count = blockLines.get(first)!;
          if (count <= drop) { first.remove(); drop -= count; continue; }
          const data = first.textContent!;
          let cut = 0;
          for (let n = 0; n < drop; n++) cut = data.indexOf("\n", cut) + 1;
          first.textContent = data.slice(cut); blockLines.set(first, count - drop); drop = 0;
        }
        // What the user is reading stays put while the oldest lines go.
        if (!follow) lines.scrollTop -= height - lines.scrollHeight;
      }
      if (output.end > shown.end) lines.append(block(shown.end));
    }
    shown = { taskId: output.taskId, first: output.omitted, end: output.end };
    if (follow) lines.scrollTop = lines.scrollHeight;
    omittedNote.hidden = !output.omitted;
    omittedNote.textContent = output.omitted ? product("benchmarkOutputOmitted", output.omitted.toLocaleString()) : "";
  }
  /** Brings the box up to the output once per frame, however many lines arrived meanwhile. */
  function renderOutput(): void {
    if (!frame && (output.taskId !== shown.taskId || output.omitted !== shown.first || output.end !== shown.end)) frame = requestAnimationFrame(paintOutput);
  }
  let targetId = "";
  let pending = false;
  let disposed = false;
  const execute = async (action: () => Promise<unknown>) => { if (pending) return; pending = true; update(state.view); try { await action(); } finally { pending = false; update(state.view); } };
  const start = async (experimental: boolean) => {
    if (experimental && !(await confirm(t("AutoSetup.experimentalBenchmarkConfirmTitle"), plainJava(t("AutoSetup.experimentalBenchmarkConfirmMessage"))))) return;
    await execute(() => run({ type: "Tuning", op: { type: "StartBenchmark", engine_id: targetId, experimental } }));
  };
  const experimental = button(t("AutoSetup.experimentalPerformance"), () => { void start(true); }); experimental.dataset.key = "performance.experimental";
  const optimize = button(t("AutoSetup.optimizePerformance"), () => { void start(false); }); optimize.className = "primary"; optimize.dataset.key = "performance.optimize";
  const importReport = button(t("MeasuredTuning.import"), () => { void execute(async () => {
    const engineId = targetId;
    const result = await run({ type: "Tuning", op: { type: "ImportMeasured", engine_id: engineId, path: null } });
    if (disposed || result?.type !== "Tuning" || result.result.type !== "MeasuredReview") return;
    const review = result.result;
    // MeasuredTuningDialog.java:60-83: show the target, scene, parameter change and paired gain.
    // The core has validated the report. Derive only its display metric, never application authority.
    const runs: unknown[] = Array.isArray(review.report.runs) ? review.report.runs : [];
    const speeds: number[] = [];
    for (let index = 0; index + 1 < runs.length; index += 2) {
      const first = runs[index], second = runs[index + 1];
      if (typeof first !== "object" || first === null || typeof second !== "object" || second === null) continue;
      if (!("profile" in first) || !("seconds" in first) || !("seconds" in second)) continue;
      if (typeof first.seconds !== "number" || typeof second.seconds !== "number" || first.seconds <= 0 || second.seconds <= 0) continue;
      const speed = first.profile === "baseline" ? first.seconds / second.seconds : second.seconds / first.seconds;
      if (Number.isFinite(speed)) speeds.push(speed);
    }
    if (!speeds.length) { await message(t("MeasuredTuning.title"), t("MeasuredTuning.rejected"), "warning"); return; }
    speeds.sort((a, b) => a - b);
    const gain = ((speeds[Math.floor(speeds.length / 2)] - 1) * 100).toLocaleString(undefined, { minimumFractionDigits: 1, maximumFractionDigits: 1 });
    const profile = latest?.profiles.find((entry) => entry.engineId === review.engine_id);
    const identity = `${profile?.name ?? ""} [${review.engine_id}]`;
    const content = document.createElement("div"); content.className = "measured-review";
    const summary = text("div", [
      t("EngineThreadPolicy.target").replace("%s", identity),
      review.report.scene === "live" ? t("MeasuredTuning.live") : t("MeasuredTuning.wholeGame"),
      `${JSON.stringify(review.report.baselineParameters)} → ${JSON.stringify(review.report.candidateParameters)}`,
      t("MeasuredTuning.gain").replace("%.1f", gain).replace("%%", "%"),
      "", t("MeasuredTuning.confirm"),
    ].join("\n"), "measured-review-summary");
    summary.tabIndex = 0; summary.setAttribute("aria-label", t("MeasuredTuning.title")); content.append(summary);
    let accepted = false;
    const prompt = formPanel(t("MeasuredTuning.title"), content);
    const accept = button(product("ok"), () => { accepted = true; void prompt.close(); }); accept.dataset.key = "performance.measured.confirm"; accept.classList.add("primary");
    const cancel = button(product("cancel"), () => prompt.close()); cancel.dataset.key = "performance.measured.cancel";
    footer(content, { primary: accept, cancel });
    await prompt.closed;
    if (!accepted || disposed) return;
    const applied = await run({ type: "Tuning", op: { type: "ConfirmMeasured", engine_id: review.engine_id, review_id: review.review_id } });
    if (!disposed && applied?.type === "Tuning" && applied.result.type === "Done") await message(t("MeasuredTuning.title"), t("MeasuredTuning.saved"));
  }); }); importReport.dataset.key = "performance.import";
  const restore = button(t("MeasuredTuning.restore"), async () => {
    if (await confirm(t("MeasuredTuning.title"), t("MeasuredTuning.restoreConfirm"))) await execute(() => run({ type: "Tuning", op: { type: "RestoreMeasured", engine_id: targetId } }));
  }); restore.dataset.key = "performance.restore";
  const controls = document.createElement("div"); controls.className = "benchmark-actions";
  actions(controls, experimental, optimize); actions(controls, importReport, restore); element.append(controls);
  function update(view: WorkbenchView | null): void {
    if (view?.tuning) latest = view.tuning;
    // Java benchmarks the inspected saved setup: the running engine's profile, else the saved default.
    const foreground = view?.engine.foreground;
    targetId = ctx.engineId ?? (foreground ? view?.settings.engine.engines[foreground.index]?.id : undefined) ?? resourceView()?.currentSetup.profileId ?? "";
    const profile = latest?.profiles.find((entry) => entry.engineId === targetId);
    const policy = profile?.policy;
    const threads = policy?.["katago-benchmark-threads"] ?? 0;
    const nnSpeed = policy?.["katago-benchmark-nn-evals-per-second"] ?? 0;
    const visitsSpeed = policy?.["katago-benchmark-visits-per-second"] ?? 0;
    nn.update(nnSpeed); visits.update(visitsSpeed);
    const measuredAt = policy?.["katago-benchmark-updated-at"] ?? 0;
    const entries = [profile?.name ?? t("EngineThreadPolicy.selectTarget"), profile?.engine, profile?.config, threads > 0 ? String(threads) : "—", profile?.model || t("AutoSetup.notFound"), policy?.["katago-benchmark-backend"] || t("AutoSetup.benchmarkCurrentBackend"), measuredAt > 0 ? new Date(measuredAt).toLocaleString() : "—"];
    entries.forEach((entry, index) => { values[index].textContent = entry || "—"; values[index].title = entry || ""; });
    notice.hidden = !profile?.b11;
    const task = latest?.task;
    const [statusText, tone] = task?.engineId === targetId ? [t("AutoSetup.benchmarking"), "neutral"] as const
      : !profile?.eligible ? [t("AutoSetup.benchmarkUnavailableShort"), "missing"] as const
      : profile.environmentStatus ? [t("B11SpeedNotice.historicalStatus"), "missing"] as const
      : threads <= 0 ? [t("AutoSetup.benchmarkNotRun"), "neutral"] as const
      : nnSpeed > 0 && visitsSpeed > 0 ? [t("AutoSetup.benchmarkDone"), "ready"] as const
      : [t("AutoSetup.benchmarkLegacyResult"), "missing"] as const;
    status.textContent = statusText; tagged(status, tone).classList.add("benchmark-status");
    const command = view?.settings.engine.engines.find((entry) => entry.id === targetId)?.command ?? "";
    details.textContent = [policy?.source === "BENCHMARK" ? t("EngineThreadPolicy.benchmark") : t("EngineThreadPolicy.cfg"), profile?.environmentStatus ? tuningText(profile.environmentStatus) : "", profile?.environmentStatus && threads > 0 ? t("B11SpeedNotice.historicalResult") : "", /(?:numSearchThreads\s*=\s*[1-9]|--?threads\s+[1-9])/i.test(command) ? t("EngineThreadPolicy.explicitOverride") : "", !profile?.eligible ? t("AutoSetup.benchmarkUnavailable") : ""].filter(Boolean).join("\n");
    // The output stays after the run, until the next one starts.
    taskArea.hidden = !task && !output.lines.length;
    progress.hidden = !task; stop.hidden = !task;
    progress.value = task?.permille ?? 0; stop.disabled = task?.cancelling ?? true;
    copy.disabled = !output.lines.length;
    renderOutput();
    // Any setup task (a download started elsewhere too) holds the benchmark and its settings.
    const busy = pending || !!task || setupBusy();
    optimize.disabled = !profile?.eligible || !profile.engine || !profile.config || !profile.model || busy;
    optimize.textContent = threads > 0 ? t("AutoSetup.optimizePerformanceAgain") : t("AutoSetup.optimizePerformance");
    experimental.hidden = !latest?.appleSilicon; experimental.disabled = optimize.disabled;
    importReport.disabled = !profile || busy;
    const scenes = policy?.["katago-measured-scenes-v1"];
    restore.disabled = !profile || busy || !scenes || (typeof scenes === "object" && Object.keys(scenes).length === 0);
  }
  const unsubscribe = onTuningChange(() => update(state.view));
  update(state.view);
  void run({ type: "Tuning", op: { type: "Refresh" } });
  return { element, update, dispose: () => { disposed = true; unsubscribe(); cancelAnimationFrame(frame); } };
}
