// 引擎设置: one non-modal window whose pages are the engine's setup (KataGoAutoSetupDialog's cards and
// what joins them); Rust owns acquisition and profiles.
import { registerViewHandler, run, state } from "../app";
import type { Asset, ExperimentalBackend, InstalledPackage, OfficialWeightView, ResourceOutcome, ResourceCommand, ResourceEngineChoice, ResourcePlanView, ResourceResult, ResourcesView, ResourceTaskView, SetupTargetView, TuningView } from "../contract/generated";
import { ask, closeBox, message } from "../dialogs";
import { footer } from "../engine/controls";
import { openSettingsAt } from "../engine/settingsTargets";
import { recentSwitch, transferText } from "../downloadProgress";
import { product, registerProduct, t } from "../i18n";
import { tuningText } from "../engine/tuningText";
import { messageText } from "../errorText";
import type { SetupCard, SetupContext } from "./card";
import { overviewCard } from "./overview";
import { locationCard } from "./location";
import { phaseText as folderPhaseText } from "./locationText";
import { backendLabel, packagesCard, packageTitle } from "./packages";
import { weightsCard } from "./weights";
import { modelName } from "./weightText";
import { accelerationCard } from "./acceleration";
import { benchmarkOutput, onTuningChange, performanceCard } from "./performance";
import { action, failureTitle, javaFormat, node, resourceText, row, selectField, size } from "./setupText";
import { outcomeText } from "./outcome";
import "./setup.css";
import { remoteComputeCard } from "../cloud/center";
import { engineListCard } from "../engine/catalog";
import { openJavaImport } from "../javaImport";

let resources: ResourcesView | null = null;
let officialWeights: OfficialWeightView[] | null = null;
let tuning: TuningView | null = null;
let refreshWindow: (() => void) | null = null;
let windowInstance: { focus(page: EngineSettingsPage, ctx: SetupContext): boolean; settleEngines(): Promise<boolean> } | null = null;

/** Both Help and Add can change the catalog while the editor still owns a draft. */
export function importJavaSettings(enginesOnly: boolean): Promise<void> {
  return openJavaImport({
    settleEngineDraft: async () => windowInstance ? windowInstance.settleEngines() : true,
    settings: () => openEngineSettings("engines"),
    resources: () => resourceCommand({ type: "OpenResourceFolder" }),
  }, enginesOnly);
}
let footerStatus = "";
/** The status stays when the computer's check, which follows by itself, is done. */
let statusKept = false;
const seenOutcomes = new Set<string>();

/** A task's 停止 names what it stops: 停止下载, 停止检查, 停止导入, 停止修复 or 停止清理. */
type StopWord = "download" | "check" | "import" | "repair" | "clean";
/** What started a task in this window: the control pressed, the page it is on, its stop's word,
 *  for a check the package it checks, and where on that page its 停止 is (`spot`). A task started
 *  elsewhere has none; the resource it works on places it instead. Kept until the task's outcome,
 *  whether the window stays open or not. */
interface TaskOrigin { key: string; page: EngineSettingsPage; stop: StopWord; resource?: string; spot?: TaskSpot; op?: ResourceCommand }
/** Where on its page a task's 停止 is beyond the page itself: 权重管理's tab and official row; an
 *  engine package's row shown for the device it works on (`backend`), with 详情 held open when it
 *  was started there. Given with the command, so it is known before the task's first view. The
 *  page reads it as it is drawn or shown again. */
export interface TaskSpot { tab?: "official" | "custom"; selected?: string; package?: { asset: string; backend: ResourceEngineChoice["backend"]; details: boolean } }
const origins = new Map<number, TaskOrigin>();
/** A command sent from a control, until its task is known: a task numbered after `after` that
 *  shows up meanwhile is that command's. */
let starting: (TaskOrigin & { after: number }) | null = null;
let lastTask = 0;
/** Where `task`'s 停止 is on its page, from the command that started it (also while its answer is
 *  on the way); nothing once it ended. */
export function taskSpot(task: number | undefined): TaskSpot | undefined {
  return task === undefined ? undefined : (origins.get(task) ?? (starting && task > starting.after && task > lastEnded ? starting : undefined))?.spot;
}
/** The latest task whose outcome arrived. One resource task runs at a time and ids grow, so a
 *  task numbered up to it is over, also when its outcome came before the answer that started it. */
let lastEnded = 0;
/** The first-use guide's tasks. A failure of one keeps Java's 一键设置失败 as its window's title:
 *  the guide is that flow, whichever task it runs. */
const guideTasks = new Set<number>();
/** A download no address delivered: whether changing the download source may help (a file on
 *  GitHub), and, for one this window started, the command 重试 sends again from the same control.
 *  Kept until the next task. */
let recovery: { origin?: TaskOrigin; changeSource: boolean } | null = null;
/** A guide command on its way, with the last task known when it was sent: a task numbered after
 *  it that ends meanwhile is that command's. */
let guideAfter: number | null = null;
/** Sends a resource command of the first-use guide (`send` does) and marks the task it starts. */
export async function guideCommand<T extends ResourceResult | string | null>(send: () => Promise<T>): Promise<T> {
  guideAfter = lastTask;
  try {
    const result = await send();
    if (result && typeof result !== "string" && result.type === "Started" && result.task > lastEnded) guideTasks.add(result.task);
    return result;
  } finally { guideAfter = null; }
}
/** The resource a task works on where its view does not name it (a check's item is "engine"),
 *  as its sender registered it; dropped with the task's outcome. */
const taskResources = new Map<number, string>();
/** Registers the resource `task` works on (an engine package's asset id for a check): that
 *  resource's place in the window shows the task's 停止. Task ids are not reused, so an entry of
 *  a task that ended first is never matched. */
export function taskResource(task: number, item: string): void { if (task > lastEnded) taskResources.set(task, item); refreshWindow?.(); }
/** The page the open window shows (null while it is closed). */
let shownPage: EngineSettingsPage | null = null;
/** The 停止 this window showed, latest last (the acceptance probe's witness of short tasks). */
const placedStops: { task: number; key: string; label: string; page: EngineSettingsPage }[] = [];
export function taskStopReport() { return placedStops.slice(); }
export function resourceView(): ResourcesView | null { return resources ?? state.view?.resources ?? null; }
/** 权重管理's official table; a view carries it only when it changed, so the last one stays. */
const noRows: OfficialWeightView[] = [];
export function officialWeightRows(): OfficialWeightView[] { return officialWeights ?? state.view?.official_weights ?? noRows; }
/** The resources as a page draws them: a task's byte counts and transfer measurements left out.
 *  A page redrawn on every progress step would drop presses on it (its 停止 among them) while a
 *  download runs. */
export function resourceShape(r: ResourcesView): string {
  return JSON.stringify({ ...r, task: r.task && { ...r.task, bytes: 0, total: 0, bytesPerSec: null, etaSecs: null, source: null, switched: null } });
}
/** The 引擎与棋谱文件夹's location is changing. The new one is in use already, and everything works,
 *  while the old one is removed. */
export function folderChanging(): boolean {
  const task = state.view?.folder.task;
  return !!task && task.phase !== "Removing";
}
export function setupBusy(): boolean { return !!resourceView()?.task || !!tuning?.task || !!resourceView()?.detecting || folderChanging(); }
export function setupStatus(text: string, kept = false): void { footerStatus = text; statusKept = kept; refreshWindow?.(); }
/** A page's own footer state changed (引擎列表's draft). */
export function refreshEngineSettings(): void { refreshWindow?.(); }
/** Rust task phases; the downloaded item is a catalog/asset identifier and stays as is. */
function phaseText(task: ResourceTaskView): string {
  switch (task.phase) {
    case "detecting": return product("setupPhaseDetecting");
    case "downloading": return product("setupPhaseDownloading");
    case "verifying": return product("setupPhaseVerifying");
    case "installing": return product("setupPhaseInstalling");
    case "cleaning": return product("setupPhaseCleaning");
    case "cancelling": return product("setupStopping");
    default: return task.phase;
  }
}

registerViewHandler((view) => {
  if (view.resources) resources = view.resources;
  if (view.official_weights) officialWeights = view.official_weights;
  if (view.tuning) tuning = view.tuning;
  // A check (the one opening this window starts among them) keeps a failed download's 重试 and
  // 修改下载源: it downloads nothing that they would replace.
  if (view.resources?.task) { lastTask = Math.max(lastTask, view.resources.task.id); if (view.resources.task.kind !== "inspect") recovery = null; }
  const outcome = view.resources?.lastOutcome;
  if (outcome) {
    finishSetupCheck(outcome);
    const guide = guideTasks.delete(outcome.task) || (guideAfter !== null && outcome.task > guideAfter);
    // Also a task that ended before the answer that started it.
    const origin = origins.get(outcome.task) ?? (starting && outcome.task > starting.after ? starting : undefined);
    origins.delete(outcome.task); taskResources.delete(outcome.task); lastEnded = Math.max(lastEnded, outcome.task);
    const id = `resource:${outcome.task}:${outcome.status}`;
    if (!seenOutcomes.has(id)) {
      seenOutcomes.add(id);
      // A finished check leaves a failed download's message and actions where they were.
      const keep = (recovery || statusKept) && outcome.operation === "Inspect" && outcome.status === "done";
      statusKept = false;
      if (!keep) {
        footerStatus = outcomeText(outcome);
        recovery = outcome.sourceFailure ? { origin: origin?.op ? origin : undefined, changeSource: outcome.followsDownloadSource } : null;
      }
      if (outcome.status === "failed") void message(guide ? t("AutoSetup.failed") : failureTitle(outcome.operation), footerStatus, "error");
    }
  }
  const benchmark = view.tuning?.outcome;
  if (benchmark) {
    const id = `tuning:${benchmark.taskId}:${benchmark.key}`;
    if (!seenOutcomes.has(id)) { seenOutcomes.add(id); footerStatus = `${tuningText(benchmark.key)}${benchmark.detail ? `\n${messageText(benchmark.detail)}` : ""}`; }
  }
  refreshWindow?.();
});

function stopWord(op: ResourceCommand): StopWord {
  switch (op.type) {
    case "Verify": case "ChooseLocalEngine": case "Inspect": return "check";
    case "ImportWeight": case "ImportHumanSlModel": case "ImportPackage": return "import";
    case "RepairAnalysisConfig": return "repair";
    case "CleanNvidiaCache": return "clean";
    default: return "download";
  }
}
/** The stop of a task started elsewhere, by the task's kind (an import stands for every task
 *  the core files under it). */
function kindWord(kind: string): StopWord {
  return kind === "inspect" || kind === "verify" || kind === "choose" ? "check" : kind === "import" ? "import" : kind === "clean" ? "clean" : "download";
}
function stopLabel(word: StopWord): string {
  return word === "download" ? t("AutoSetup.stopDownload") : product({ check: "setupStopCheck", import: "setupStopImport", repair: "setupStopRepair", clean: "setupStopClean" }[word]);
}
function taskOrigin(task: ResourceTaskView): TaskOrigin | undefined {
  return origins.get(task.id) ?? (starting && task.id > starting.after ? starting : undefined);
}
/** The page that shows a task's place: its control's, else the page of the resource it works on. */
function taskPage(task: ResourceTaskView): EngineSettingsPage {
  const origin = taskOrigin(task); if (origin) return origin.page;
  switch (task.kind) {
    case "download": return resourceView()?.packages.some((a) => a.id === task.item) ? "packages" : task.item === "cuda" || task.item === "tensorrt" ? "acceleration" : "weights";
    case "verify": return (taskResources.get(task.id) ?? task.item) === "local" ? "overview" : "packages";
    case "repair": case "clean": return "acceleration";
    case "inspect": case "choose": return "overview";
    default: return "packages";
  }
}
async function cancelTask(): Promise<void> {
  const task = resourceView()?.task;
  if (!task?.cancellable) return;
  const result = await run({ type: "Resource", op: { type: "CancelTask", task: task.id } });
  // 停止 pressed as the task ended: it is over either way, nothing to report.
  const refusal = result?.type === "Refused" ? result.message_key : result?.type === "Resource" && result.result.type === "Refused" ? result.result.message_key : null;
  if (!result) setupStatus(t("AutoSetup.failed"));
  else if (refusal && refusal !== "AutoSetup.taskStale") { setupStatus(resourceText(refusal)); await message(t("AutoSetup.failed"), resourceText(refusal), "warning"); }
}

/** Also handles immediate refusals and profile previews; background completions arrive in the
 *  view. `from` is the data-key of the window's control that sends it: the task it starts shows
 *  its 停止 there, at `spot` on its page. */
export async function resourceCommand(op: ResourceCommand, from?: string, spot?: TaskSpot): Promise<ResourceResult | null> {
  if (!from || !shownPage) return send(op);
  const origin: TaskOrigin = { key: from, page: shownPage, stop: stopWord(op), resource: op.type === "Verify" ? op.target.assetId : undefined, spot, op };
  starting = { ...origin, after: lastTask };
  try {
    const result = await send(op);
    // Not for a task already over (its outcome came first): nothing would remove it.
    if (result?.type === "Started" && result.task > lastEnded) origins.set(result.task, origin);
    return result;
  } finally { starting = null; refreshWindow?.(); }
}
async function send(op: ResourceCommand): Promise<ResourceResult | null> {
  const result = await run({ type: "Resource", op });
  if (!result) { setupStatus(t("AutoSetup.failed")); return null; }
  if (result.type === "Refused") { setupStatus(messageText(result.message_key, resourceText)); return null; }
  if (result.type !== "Resource") return null;
  const r = result.result;
  if (r.type === "Refused") {
    setupStatus(resourceText(r.message_key));
    await message(guideAfter !== null ? t("AutoSetup.failed") : failureTitle(op.type), resourceText(r.message_key), "warning");
  } else if (r.type === "Plan") await confirmSetup(r.plan);
  if (r.type === "Done" && op.type === "ApplySetup") setupStatus(t("AutoSetup.setupDone"));
  return r;
}

/** Installed and current: the receipt names this catalog asset, carries its archive digest and is usable.
 *  A same-id package with another digest is a previous package and is never used for this asset. */
export function currentPackage(r: ResourcesView, assetId: string, backend?: ExperimentalBackend): InstalledPackage | undefined {
  const asset = r.packages.find((a) => a.id === assetId); if (!asset) return undefined;
  const digest = asset.sha256.toLowerCase();
  return r.inventory.packages.find((p) => p.receipt.assetId === asset.id && p.receipt.archiveSha256.toLowerCase() === digest && p.usable && (backend === undefined || p.receipt.experimentalBackend === backend));
}
const experimentalBackends: readonly ExperimentalBackend[] = ["direct-ml", "open-vino-gpu", "open-vino-npu", "rocm-gfx103x", "rocm-gfx110x", "rocm-gfx1151", "rocm-gfx120x"];
/** Experimental backend variants an asset provides, derived from its backend and ROCm GPU family. */
export function assetBackends(asset: Asset): ExperimentalBackend[] {
  const names: string[] = asset.backend === "directml" ? ["direct-ml"] : asset.backend === "openvino" ? ["open-vino-gpu", "open-vino-npu"] : asset.backend === "rocm" && asset.gpuFamily ? [`rocm-${asset.gpuFamily.toLowerCase()}`] : [];
  return experimentalBackends.filter((b) => names.includes(b));
}
export function packageTarget(installed: InstalledPackage): ResourceEngineChoice | null {
  const r = resourceView(); const config = r?.inventory.gtpConfig;
  if (!config) return null;
  return { assetId: installed.receipt.assetId, executable: installed.executable, config, backend: installed.receipt.experimentalBackend, updateProfileId: null };
}
export function setupVerified(target: ResourceEngineChoice | null): boolean {
  const r = resourceView(); if (!r || !target) return false;
  const checked = r.verifications[target.executable];
  if (checked) return checked.status === "VALID" || checked.status === "ACTIVE";
  const foreground = state.view?.engine.foreground;
  return r.currentSetup.executable === target.executable && r.currentSetup.discoverySource === "foreground"
    && !!r.currentSetup.engineVersion && !!foreground?.ready && foreground.katago;
}
/** The current setup works: its engine runs in the foreground, or its last check passed. */
export function setupHealthy(): boolean {
  const r = resourceView(); if (!r) return false;
  const s = r.currentSetup, foreground = state.view?.engine.foreground;
  if (foreground?.ready && s.discoverySource === "foreground") return true;
  const checked = r.verificationExecutable === (s.executable ?? r.chosenEngine?.executable) ? r.verification : null;
  return checked?.status === "VALID" || checked?.status === "ACTIVE";
}
function weightFits(r: ResourcesView, path: string, executable?: string): boolean {
  return !r.gomokuWeights.includes(path) && !(executable && r.nonOnnxPrograms.includes(executable) && r.onnxWeights.includes(path));
}
export function goWeights(r: ResourcesView, executable?: string) {
  return r.inventory.weights.filter((w) => weightFits(r, w.path, executable));
}
function setupWeights(r: ResourcesView, executable: string, weight?: string): Set<string> {
  const candidates = new Set<string>();
  for (const path of [weight, r.chosenWeight, r.currentSetup.weight, ...r.setupTargets.map((t) => t.weight)]) {
    if (path && weightFits(r, path, executable)) candidates.add(path);
  }
  for (const w of goWeights(r, executable)) candidates.add(w.path);
  return candidates;
}
export function hasSetupWeight(r: ResourcesView, executable: string): boolean { return setupWeights(r, executable).size > 0; }

/** 确认引擎配置's first step: the weight (`weight` chosen; the list holds the downloaded weights,
 *  the one in use and the chosen one) beside `profile`, the profile list. Resolves the chosen
 *  weight, or null when there is none or the user cancels. */
async function chooseSetup(r: ResourcesView, profile: HTMLSelectElement, executable: string | null, weight?: string): Promise<string | null> {
  const body = node("div", "", "setup-plan"); body.append(node("p", product("setupPlanIntro")));
  const weights = node("select"); weights.dataset.key = "setup.plan.weight";
  const populate = (initial?: string) => {
    const entry = r.setupTargets.find((p) => p.profileId === profile.value);
    const candidates = setupWeights(r, executable ?? entry!.executable, weight);
    const preferred = initial ?? (executable ? entry?.weight : weights.value);
    weights.replaceChildren();
    for (const path of candidates) { const o = node("option", path); o.value = path; weights.append(o); }
    if (preferred && candidates.has(preferred)) weights.value = preferred;
    weights.title = weights.value;
  };
  populate(weight);
  if (!weights.value) { await message(t("AutoSetup.title"), t("AutoSetup.needWeight"), "warning"); return null; }
  profile.onchange = () => populate();
  weights.onchange = () => { weights.title = weights.value; };
  body.append(selectField(product("setupPlanWeight"), weights), selectField(product("setupTargetProfile"), profile));
  return await ask(product("setupPlanTitle"), body, t("AutoSetup.autoSetup"), product("cancel")) ? weights.value : null;
}
/** `targets` (profiles a setup may update, as Rust lists them: managed ones by ownership, and local
 *  KataGo engines whose command names their weights) as choices; 新增托管引擎配置 first when `add`. */
function profileList(targets: readonly SetupTargetView[], add: boolean): HTMLSelectElement {
  const profile = node("select"); profile.dataset.key = "setup.plan.profile";
  if (add) { const o = node("option", product("setupNewProfile")); o.value = ""; profile.append(o); }
  for (const p of targets) {
    const option = node("option", product(p.kind === "Managed" ? "setupUpdateManagedNamed" : "setupUpdateLocalNamed", p.name)); option.value = p.profileId; profile.append(option);
  }
  return profile;
}
/** 使用此权重 keeps the target's program; only offer entries that can use this model. */
export function weightTargets(r: ResourcesView, weight?: string): SetupTargetView[] {
  return r.setupTargets.filter((p) => p.replacesWeight && (!weight || weightFits(r, weight, p.executable)));
}
function needsCudaCheck(r: ResourcesView, target: ResourceEngineChoice): boolean {
  if (r.machine?.cudaCompatibility !== "PROBE_REQUIRED") return false;
  // A local selection can point at an installed package through an alias.
  return target.assetId === "local" || r.packages.some((a) => a.id === target.assetId && a.backend === "cuda");
}

/** A failed CUDA probe rules out that combination. The picker can still offer another
 *  weight: planSetup always checks the final choice before requesting a plan. */
export function canChooseSetup(target: ResourceEngineChoice | null): boolean {
  const r = resourceView();
  if (!target || !r || setupBusy()) return false;
  return setupVerified(target) || (r.retryableCuda.includes(target.executable)
    && needsCudaCheck(r, target) && hasSetupWeight(r, target.executable));
}

/** Bind both the check and the confirmation to the user's selection, even if the
 *  foreground changes during the check. Disposing the originating page cancels the handoff. */
export function packageSetup(origin: "packages" | "acceleration") {
  let disposed = false;
  let pending: { task: ResourceOutcome["task"]; apply: () => Promise<unknown> } | null = null;
  function complete() {
    const outcome = resourceView()?.lastOutcome;
    if (!pending || outcome?.task !== pending.task) return;
    const { apply } = pending; pending = null;
    if (outcome.status === "done") queueMicrotask(() => { if (!disposed) void apply(); });
  }
  async function use(installed: InstalledPackage, from: string, preferred?: string) {
    const r = resourceView(), target = packageTarget(installed);
    if (!r || !target || setupBusy()) return;
    const profile = profileList(r.setupTargets, true);
    if (preferred && r.setupTargets.some((p) => p.profileId === preferred)) profile.value = preferred;
    const weight = await chooseSetup(r, profile, target.executable);
    if (!weight || disposed) return;
    const engine = { ...target, updateProfileId: profile.value || null };
    const apply = () => resourceCommand({ type: "PlanSetup", engine, weight, scope: "Engine" });
    const probe = needsCudaCheck(r, engine);
    if (origin === "packages" && !probe && setupVerified(engine)) { await apply(); return; }
    const result = await resourceCommand({ type: "Verify", target: engine, weight }, from);
    if (!disposed && result?.type === "Started") { pending = { task: result.task, apply }; complete(); }
  }
  return { use, complete, dispose() { disposed = true; pending = null; } };
}
// The guide must await the check and the actual confirmation before advancing.
// A task can finish before its Started reply. Only its own outcome can authorize the plan.
let setupCheck: { task: number; resolve: (ok: boolean) => void } | null = null;
function finishSetupCheck(outcome: ResourceOutcome) {
  if (!setupCheck || outcome.task < setupCheck.task) return;
  setupCheck.resolve(outcome.task === setupCheck.task && outcome.status === "done");
  setupCheck = null;
}
async function verifySetupChoice(target: ResourceEngineChoice, weight: string): Promise<boolean> {
  const send = () => resourceCommand({ type: "Verify", target, weight }, "setup.useLocal");
  const result = await (windowInstance ? send() : guideCommand(send));
  if (result?.type !== "Started") return false;
  taskResource(result.task, target.assetId);
  const outcome = resourceView()?.lastOutcome;
  if (outcome && outcome.task >= result.task) return outcome.task === result.task && outcome.status === "done";
  const { promise, resolve } = Promise.withResolvers<boolean>();
  setupCheck = { task: result.task, resolve };
  return promise;
}

/** 使用此配置… (and 初始化设置's engine): `target` added as a managed profile, or written into the
 *  profile chosen, before Rust captures the exact change. */
export async function planSetup(target: ResourceEngineChoice, weight?: string): Promise<void> {
  const r = resourceView(); if (!r || setupBusy()) return;
  const profile = profileList(r.setupTargets, true);
  const chosen = await chooseSetup(r, profile, target.executable, weight); if (chosen === null) return;
  const engine = { ...target, updateProfileId: profile.value || null };
  if (needsCudaCheck(r, engine) || !setupVerified(engine)) {
    const owner = windowInstance;
    if (!await verifySetupChoice(engine, chosen) || owner !== windowInstance) return;
  }
  await resourceCommand({ type: "PlanSetup", engine, weight: chosen, scope: "Engine" });
}
/** 使用此权重: `weight` written into an existing profile, its -model only. Chosen first: the profile
 *  in use, unless it is one of `usedBy` (those already using it); then the first that does not.
 *  New engines come from 引擎包 and 引擎列表; with no profile to update there is nothing. */
export async function planWeight(weight: string, usedBy: readonly string[]): Promise<void> {
  const r = resourceView(), targets = r ? weightTargets(r, weight) : []; if (!r || setupBusy() || !targets.length) return;
  const profile = profileList(targets, false), current = r.currentSetup.profileId;
  const ids = targets.map((p) => p.profileId), free = (id: string) => !usedBy.includes(id);
  const first = [current, ...ids].find((id): id is string => !!id && ids.includes(id) && free(id));
  if (first) profile.value = first;
  else if (current && ids.includes(current)) profile.value = current;
  const chosen = await chooseSetup(r, profile, null, weight); if (chosen === null) return;
  // The update keeps the profile's own program: only the profile names the engine.
  await resourceCommand({ type: "PlanSetup", engine: { assetId: "local", executable: "", config: "", backend: null, updateProfileId: profile.value }, weight: chosen, scope: "Weight" });
}
/** A command line on the full width under its name; `other` marks the part that differs from it,
 *  widened to whole path parts and words. The line wraps at its spaces only: each run of non-space
 *  characters is one word, broken inside only when it is wider than the line. */
function commandRow(host: HTMLElement, label: string, command: string, key: string, other?: string): void {
  const el = node("div", "", "setup-info-row setup-plan-command"), value = node("code", "", "setup-info-value");
  value.dataset.key = key;
  let start = 0, end = 0;
  if (other !== undefined && other !== command) {
    const same = Math.min(command.length, other.length), edge = /[\s"'=/\\]/;
    let tail = 0;
    while (start < same && command[start] === other[start]) start++;
    while (tail < same - start && command[command.length - 1 - tail] === other[other.length - 1 - tail]) tail++;
    end = command.length - tail;
    while (start > 0 && !edge.test(command[start - 1])) start--;
    while (end < command.length && !edge.test(command[end])) end++;
  }
  // The marked part spans words and spaces: each piece is marked, rounded only at its two ends.
  const marks: HTMLElement[] = [];
  const append = (to: HTMLElement, at: number, text: string) => {
    const from = Math.max(start, at), until = Math.min(end, at + text.length);
    if (from >= until) { to.append(text); return; }
    const mark = node("mark", command.slice(from, until)); marks.push(mark);
    to.append(command.slice(at, from), mark, command.slice(until, at + text.length));
  };
  for (const m of command.matchAll(/\s+|\S+/g)) {
    if (/\s/.test(m[0])) append(value, m.index, m[0]);
    else { const word = node("span", "", "setup-command-word"); append(word, m.index, m[0]); value.append(word); }
  }
  marks[0]?.classList.add("setup-mark-start"); marks.at(-1)?.classList.add("setup-mark-end");
  el.append(node("span", label), value); host.append(el);
}
async function confirmSetup(plan: ResourcePlanView): Promise<void> {
  const body = node("div", "", "setup-plan");
  const target = resourceView()?.setupTargets.find((p) => p.profileId === plan.replacesProfileId);
  body.append(node("strong", product(!plan.replacesProfileId ? "setupNewProfile" : target?.kind === "LocalKataGo" ? "setupUpdateLocal" : "setupUpdateProfile")));
  // An added profile is named here; left blank it takes the default the placeholder shows.
  const name = node("input"); name.type = "text"; name.placeholder = plan.name; name.dataset.key = "setup.plan.name";
  if (plan.previousCommand != null) {
    row(body, product("setupName"), plan.name);
    commandRow(body, product("setupCommandBefore"), plan.previousCommand, "setup.plan.before", plan.command);
    commandRow(body, product("setupCommandAfter"), plan.command, "setup.plan.after", plan.previousCommand);
  } else {
    const nameLabel = node("label", product("setupName")); nameLabel.append(name); body.append(nameLabel);
    commandRow(body, product("setupCommand"), plan.command, "setup.plan.command");
  }
  const makeDefault = node("input"); makeDefault.type = "checkbox"; makeDefault.checked = plan.isDefault; makeDefault.dataset.key = "setup.plan.default";
  const switchNow = node("input"); switchNow.type = "checkbox"; switchNow.checked = false; switchNow.dataset.key = "setup.plan.switch";
  const defaultLabel = node("label"); defaultLabel.append(makeDefault, product("setupMakeDefault"));
  const switchLabel = node("label"); switchLabel.append(switchNow, product("setupSwitchNow")); body.append(defaultLabel, switchLabel);
  if (await ask(product("setupPlanTitle"), body, t("AutoSetup.autoSetup"), product("cancel"))) {
    await resourceCommand({ type: "ApplySetup", plan: plan.id, make_default: makeDefault.checked, switch_now: switchNow.checked, name: plan.previousCommand == null ? name.value : null });
  }
}
export async function downloadPackage(asset: Asset, backend: ResourceEngineChoice["backend"] = null, from?: string): Promise<void> {
  if (setupBusy()) return;
  const r = resourceView(), name = backend ? backendLabel(backend) : r ? packageTitle(asset, r.packages) : asset.id;
  const text = asset.releaseTier === "experimental"
    ? javaFormat(t("AutoSetup.experimentalBackendConfirm"), name, size(asset.sizeBytes))
    : product("setupDownloadConfirm", name, size(asset.sizeBytes));
  const body = node("p", text);
  if (await ask(t("AutoSetup.title"), body, t("AutoSetup.downloadShort"), product("cancel"), true)) {
    await resourceCommand({ type: "Download", item: { type: "Package", asset: asset.id, confirmed: true, backend } }, from, { package: { asset: asset.id, backend, details: false } });
  }
}

// The window's title; a task's 停止 where it started (停止下载 is Java's), its state while it stops,
// a weight row's download state, and the footer's way back to the task's page.
registerProduct({
  ZhCn: { engineSettingsTitle: "引擎设置", setupStopCheck: "停止检查", setupStopImport: "停止导入", setupStopRepair: "停止修复", setupStopClean: "停止清理", setupStopping: "正在停止…", setupRowDownloading: "下载中 {0}", setupTaskGoTo: "单击回到「{0}」" },
  ZhTw: { engineSettingsTitle: "引擎設定", setupStopCheck: "停止檢查", setupStopImport: "停止匯入", setupStopRepair: "停止修復", setupStopClean: "停止清理", setupStopping: "正在停止…", setupRowDownloading: "下載中 {0}", setupTaskGoTo: "按一下回到「{0}」" },
  EnUs: { engineSettingsTitle: "Engine settings", setupStopCheck: "Stop check", setupStopImport: "Stop import", setupStopRepair: "Stop repair", setupStopClean: "Stop cleanup", setupStopping: "Stopping…", setupRowDownloading: "Downloading {0}", setupTaskGoTo: "Click to go back to {0}" },
  JaJp: { engineSettingsTitle: "エンジン設定", setupStopCheck: "確認を停止", setupStopImport: "インポートを停止", setupStopRepair: "修復を停止", setupStopClean: "クリーンアップを停止", setupStopping: "停止しています…", setupRowDownloading: "ダウンロード中 {0}", setupTaskGoTo: "クリックで「{0}」に戻る" },
  KoKr: { engineSettingsTitle: "엔진 설정", setupStopCheck: "확인 중지", setupStopImport: "가져오기 중지", setupStopRepair: "복구 중지", setupStopClean: "정리 중지", setupStopping: "중지하는 중…", setupRowDownloading: "다운로드 중 {0}", setupTaskGoTo: "클릭하면 「{0}」 페이지로 돌아갑니다" },
  ThTh: { engineSettingsTitle: "การตั้งค่าเอนจิน", setupStopCheck: "หยุดตรวจสอบ", setupStopImport: "หยุดนำเข้า", setupStopRepair: "หยุดซ่อม", setupStopClean: "หยุดทำความสะอาด", setupStopping: "กำลังหยุด…", setupRowDownloading: "กำลังดาวน์โหลด {0}", setupTaskGoTo: "คลิกเพื่อกลับไปที่หน้า “{0}”" },
});

// 确认引擎配置: the choice of engine entry, the before / after commands and why a plan was refused.
registerProduct({
  ZhCn: {
    setupPlanIntro: "选择权重和引擎条目。更新已有条目时，下一步会列出改前和改后的命令，确认后才保存。",
    setupUpdateManagedNamed: "更新托管引擎条目：{0}", setupUpdateLocalNamed: "更新引擎条目：{0}", setupUpdateLocal: "更新引擎条目",
    setupPlanWeight: "权重", setupCommandBefore: "改前命令", setupCommandAfter: "改后命令",
    setupTargetGone: "所选的引擎条目已被删除，或已改成不能在这里更新的引擎，没有作任何修改。请重新选择。",
    setupCommandFileMissing: "所选引擎的命令里找不到要替换的 -model 或 -config（或同一项写了不止一次），没有作任何修改。可以改为新增托管引擎条目。",
    setupCommandUnquotable: "所选路径同时含有单引号和双引号，命令写不进去，没有作任何修改。请换一个文件夹里的文件。",
    setupVersionUnknown: "这个权重需要 KataGo 1.17 或更高版本，所选引擎的版本还不知道，没有作任何修改。请先切换到这个引擎，等它启动后再试。",
    setupEngineUnchecked: "还不知道所选引擎能否启动，没有作任何修改。请先在引擎包页检查这个引擎，或改为更新已有的引擎条目。",
  },
  ZhTw: {
    setupPlanIntro: "選擇權重和引擎條目。更新既有條目時，下一步會列出修改前和修改後的命令，確認後才儲存。",
    setupUpdateManagedNamed: "更新託管引擎條目：{0}", setupUpdateLocalNamed: "更新引擎條目：{0}", setupUpdateLocal: "更新引擎條目",
    setupPlanWeight: "權重", setupCommandBefore: "修改前命令", setupCommandAfter: "修改後命令",
    setupTargetGone: "所選的引擎條目已被刪除，或已改成無法在這裡更新的引擎，沒有做任何修改。請重新選擇。",
    setupCommandFileMissing: "所選引擎的命令裡找不到要取代的 -model 或 -config（或同一項寫了不只一次），沒有做任何修改。可以改為新增託管引擎條目。",
    setupCommandUnquotable: "所選路徑同時含有單引號和雙引號，命令寫不進去，沒有做任何修改。請改選其他資料夾裡的檔案。",
    setupVersionUnknown: "這個權重需要 KataGo 1.17 或更新版本，所選引擎的版本還不知道，沒有做任何修改。請先切換到這個引擎，等它啟動後再試。",
    setupEngineUnchecked: "還不知道所選引擎能否啟動，沒有做任何修改。請先在引擎套件頁檢查這個引擎，或改為更新既有的引擎條目。",
  },
  EnUs: {
    setupPlanIntro: "Choose the weight and the engine entry. When you update an existing entry, the next step shows its command before and after; nothing is saved until you confirm.",
    setupUpdateManagedNamed: "Update managed entry: {0}", setupUpdateLocalNamed: "Update engine entry: {0}", setupUpdateLocal: "Update engine entry",
    setupPlanWeight: "Weight", setupCommandBefore: "Current command", setupCommandAfter: "New command",
    setupTargetGone: "The chosen engine entry was removed or changed to an engine that can't be updated here. Nothing was changed; choose again.",
    setupCommandFileMissing: "The chosen engine's command doesn't name a single -model or -config to replace. Nothing was changed; you can add a new managed entry instead.",
    setupCommandUnquotable: "The chosen path has both single and double quotes, which the command can't hold. Nothing was changed; choose a file in another folder.",
    setupVersionUnknown: "This weight needs KataGo 1.17 or later, and the chosen engine's version isn't known yet. Nothing was changed; switch to that engine, let it start, then try again.",
    setupEngineUnchecked: "The chosen engine hasn't been checked to see that it starts. Nothing was changed; check it on the Engine packages page first, or update an existing engine entry instead.",
  },
  JaJp: {
    setupPlanIntro: "ウェイトとエンジン項目を選択してください。既存の項目を更新する場合は、次の画面で変更前と変更後のコマンドを表示し、確認するまで保存しません。",
    setupUpdateManagedNamed: "管理対象のエンジン項目を更新：{0}", setupUpdateLocalNamed: "エンジン項目を更新：{0}", setupUpdateLocal: "エンジン項目を更新",
    setupPlanWeight: "ウェイト", setupCommandBefore: "変更前のコマンド", setupCommandAfter: "変更後のコマンド",
    setupTargetGone: "選択したエンジン項目は削除されたか、ここでは更新できないエンジンに変更されました。何も変更していません。もう一度選択してください。",
    setupCommandFileMissing: "選択したエンジンのコマンドに、置き換える -model または -config が 1 つだけ含まれていません。何も変更していません。代わりに新しい管理対象のエンジン項目を追加できます。",
    setupCommandUnquotable: "選んだパスにシングルクォートとダブルクォートの両方が含まれていて、コマンドに書き込めません。何も変更していません。別のフォルダーのファイルを選んでください。",
    setupVersionUnknown: "このウェイトには KataGo 1.17 以降が必要ですが、選択したエンジンのバージョンがまだわかりません。何も変更していません。そのエンジンに切り替えて起動してから、もう一度お試しください。",
    setupEngineUnchecked: "選択したエンジンが起動できるかまだ確認していません。何も変更していません。先にエンジンパッケージで確認するか、既存のエンジン項目を更新してください。",
  },
  KoKr: {
    setupPlanIntro: "가중치와 엔진 항목을 선택하세요. 기존 항목을 업데이트하면 다음 단계에서 변경 전후의 명령을 보여 주며, 확인하기 전에는 저장하지 않습니다.",
    setupUpdateManagedNamed: "관리형 엔진 항목 업데이트: {0}", setupUpdateLocalNamed: "엔진 항목 업데이트: {0}", setupUpdateLocal: "엔진 항목 업데이트",
    setupPlanWeight: "가중치", setupCommandBefore: "변경 전 명령", setupCommandAfter: "변경 후 명령",
    setupTargetGone: "선택한 엔진 항목이 삭제되었거나 여기서 업데이트할 수 없는 엔진으로 바뀌었습니다. 아무것도 변경하지 않았습니다. 다시 선택하세요.",
    setupCommandFileMissing: "선택한 엔진의 명령에 바꿀 -model 또는 -config가 하나만 있지 않습니다. 아무것도 변경하지 않았습니다. 대신 새 관리형 엔진 항목을 추가할 수 있습니다.",
    setupCommandUnquotable: "선택한 경로에 작은따옴표와 큰따옴표가 모두 있어 명령에 넣을 수 없습니다. 아무것도 변경하지 않았습니다. 다른 폴더의 파일을 선택하세요.",
    setupVersionUnknown: "이 가중치는 KataGo 1.17 이상이 필요하지만 선택한 엔진의 버전을 아직 알 수 없습니다. 아무것도 변경하지 않았습니다. 그 엔진으로 전환해 시작한 뒤 다시 시도하세요.",
    setupEngineUnchecked: "선택한 엔진이 실행되는지 아직 확인하지 않았습니다. 아무것도 변경하지 않았습니다. 먼저 엔진 패키지에서 확인하거나 기존 엔진 항목을 업데이트하세요.",
  },
  ThTh: {
    setupPlanIntro: "เลือกโมเดลและเอนจินในรายการ เมื่ออัปเดตเอนจินในรายการที่มีอยู่ ขั้นถัดไปจะแสดงคำสั่งก่อนและหลังการเปลี่ยนแปลง และจะยังไม่บันทึกจนกว่าคุณจะยืนยัน",
    setupUpdateManagedNamed: "อัปเดตเอนจินในรายการที่จัดการ: {0}", setupUpdateLocalNamed: "อัปเดตเอนจินในรายการ: {0}", setupUpdateLocal: "อัปเดตเอนจินในรายการ",
    setupPlanWeight: "โมเดล", setupCommandBefore: "คำสั่งก่อนเปลี่ยน", setupCommandAfter: "คำสั่งหลังเปลี่ยน",
    setupTargetGone: "เอนจินในรายการที่เลือกถูกลบหรือถูกเปลี่ยนเป็นเอนจินที่อัปเดตที่นี่ไม่ได้ จึงไม่ได้เปลี่ยนแปลงอะไร โปรดเลือกใหม่",
    setupCommandFileMissing: "คำสั่งของเอนจินที่เลือกไม่มี -model หรือ -config ที่จะแทนที่เพียงรายการเดียว จึงไม่ได้เปลี่ยนแปลงอะไร คุณเพิ่มเอนจินในรายการที่จัดการใหม่แทนได้",
    setupCommandUnquotable: "พาธที่เลือกมีทั้งอัญประกาศเดี่ยวและอัญประกาศคู่ ซึ่งใส่ในคำสั่งไม่ได้ จึงไม่ได้เปลี่ยนแปลงอะไร โปรดเลือกไฟล์จากโฟลเดอร์อื่น",
    setupVersionUnknown: "โมเดลนี้ต้องใช้ KataGo 1.17 หรือใหม่กว่า แต่ยังไม่ทราบเวอร์ชันของเอนจินที่เลือก จึงไม่ได้เปลี่ยนแปลงอะไร โปรดสลับไปใช้เอนจินนั้นให้เริ่มทำงานก่อน แล้วลองอีกครั้ง",
    setupEngineUnchecked: "ยังไม่ได้ตรวจสอบว่าเอนจินที่เลือกเริ่มทำงานได้ จึงไม่ได้เปลี่ยนแปลงอะไร โปรดตรวจสอบในแพ็กเกจเอนจินก่อน หรืออัปเดตเอนจินในรายการที่มีอยู่แทน",
  },
});

/** The window's pages in order, a hairline between groups. Adding a page is one entry here; its
 *  key is then a page the opener takes. */
const NAV = [
  { group: "engines", page: "overview", title: () => t("AutoSetup.navOverview"), card: overviewCard },
  { group: "engines", page: "engines", title: () => t("AutoSetup.navEngineList"), card: engineListCard },
  { group: "resources", page: "location", title: () => t("AutoSetup.navLocation"), card: locationCard },
  { group: "resources", page: "packages", title: () => t("AutoSetup.navPackages"), card: packagesCard },
  { group: "resources", page: "weights", title: () => t("AutoSetup.navWeights"), card: weightsCard },
  { group: "resources", page: "acceleration", title: () => t("AutoSetup.navAcceleration"), card: accelerationCard },
  { group: "resources", page: "performance", title: () => t("AutoSetup.navBenchmark"), card: performanceCard },
  { group: "remote", page: "remote", title: () => t("Menu.remoteCompute"), card: remoteComputeCard },
] as const;

/** A page of the 引擎设置 window. */
export type EngineSettingsPage = (typeof NAV)[number]["page"];

/** Pages no setup task holds: 引擎列表 (MoreEngines, which Java opened whatever ran) and 远程算力
 *  (Java's separate center). Their own entries still show them while a task runs, and they stay
 *  usable meanwhile; the navigation stays held. */
const FREE_PAGES: Partial<Record<EngineSettingsPage, true>> = { engines: true, remote: true };

/** The footer's line for the task running: its bold name (the phase, as the progress titles
 *  read), what it works on in short, how much is done (`count`), the download's speed and time
 *  left (`rate`), where a download comes from or the source it just switched to, the whole of it
 *  for the tooltip, and the page that shows its 停止. A benchmark's line is its latest output, as
 *  before. */
interface TaskLine { name: string; object: string; count: string; rate: string; source: string; fraction: number | null; full: string; page: EngineSettingsPage }
function taskLine(): TaskLine | null {
  const r = resourceView(), task = r?.task, benchmark = tuning?.task, folder = state.view?.folder.task;
  if (folder) {
    const name = product("folderTaskName"), object = folderPhaseText(folder);
    return { name, object, count: "", rate: "", source: "", fraction: folder.total ? folder.done / folder.total : null, full: `${name} · ${object}`, page: "location" };
  }
  if (task) {
    const name = phaseText(task);
    // A package by the hardware it is for, as its row names it; a weight by its model.
    const asset = r.packages.find((a) => a.id === task.item), model = r.models.find((m) => m.id === task.item);
    const nvidia: Record<string, string> = { cuda: "CUDA／cuDNN", tensorrt: "TensorRT" };
    const object = task.kind === "download" ? asset ? packageTitle(asset, r.packages) : model ? modelName(product, model) : nvidia[task.item] ?? weightShort(task.item)
      : task.kind === "repair" || task.kind === "clean" ? "TensorRT" : "";
    const counting = task.phase === "downloading";
    const fraction = counting && task.total ? Math.min(1, Number(task.bytes) / Number(task.total)) : null;
    const transfer = counting ? transferText(task) : null;
    const count = [counting && task.bytes ? size(task.bytes) + (task.total ? ` / ${size(task.total)}` : "") : "", fraction == null ? "" : `${Math.floor(fraction * 100)}%`].filter(Boolean).join(" · ");
    const rate = [transfer?.speed, transfer?.remaining].filter(Boolean).join(" · ");
    // A switch is told in place of the source for a moment, then the new source shows.
    const source = (counting && recentSwitch(`resource:${task.id}`, task.switched, () => refreshWindow?.())) || (transfer?.source ?? "");
    const full = [name, task.kind === "download" && object !== task.item ? `${object} (${task.item})` : object, count, rate, source].filter(Boolean).join(" · ");
    return { name, object, count, rate, source, fraction, full, page: taskPage(task) };
  }
  if (benchmark) {
    const name = benchmark.cancelling ? product("setupStopping") : t("AutoSetup.benchmarking"), output = benchmarkOutput();
    const object = output.taskId === benchmark.id ? output.lines.at(-1) ?? "" : "", fraction = Math.min(1, benchmark.permille / 1000);
    const count = `${Math.floor(fraction * 100)}%`;
    return { name, object, count, rate: "", source: "", fraction, full: [name, object, count].filter(Boolean).join(" · "), page: "performance" };
  }
  return null;
}
/** An official network's short name: its size and training step (b18c384 s9996M). */
function weightShort(name: string): string {
  const m = /(b\d+c\d+)\w*-(s\d+M?)/.exec(name);
  return m ? `${m[1]} ${m[2]}` : name.replace(/\.(bin|txt)\.gz$/, "");
}

/** Marks a control that starts a task or changes the engine resources: it is not usable while a
 *  task runs (the window says why), except as that task's 停止. */
export function starts<T extends HTMLElement>(el: T): T { el.dataset.starts = ""; return el; }
/** Marks `el` as the place of a task this window did not start, working on `kind`:`item` (the
 *  task view's kind and item, or the resource registered for it): a button becomes its 停止,
 *  another element takes one at its end. A control can be the place of several. */
export function taskPlace<T extends HTMLElement>(el: T, kind: string, item: string): T {
  el.dataset.taskPlace = el.dataset.taskPlace ? `${el.dataset.taskPlace}\n${kind}:${item}` : `${kind}:${item}`; return el;
}
/** Marks a resource row's state that reads 下载中 N% while `item` downloads. */
export function taskProgress<T extends HTMLElement>(el: T, item: string): T { el.dataset.taskProgress = item; return el; }

/** Opens the 引擎设置 window at `page`, or brings the open one forward and shows `page` there (not
 *  while a task runs, which holds the navigation, except for FREE_PAGES); `ctx.packageId` brings
 *  that package's row into view on the packages page, `ctx.engineId` selects that entry on the
 *  engine list. Resolves whether the window shows `page`. */
export async function openEngineSettings(page: EngineSettingsPage = "overview", ctx: SetupContext = {}): Promise<boolean> {
  if (windowInstance) return windowInstance.focus(page, ctx);
  const previous = document.activeElement as HTMLElement | null;
  const title = product("engineSettingsTitle");
  const frame = node("section", "", "auto-setup-window"); frame.dataset.key = "auto-setup"; frame.tabIndex = -1;
  frame.setAttribute("role", "dialog"); frame.setAttribute("aria-modal", "false"); frame.setAttribute("aria-label", title);
  const heading = node("header", "", "modal-title setup-title"); heading.append(node("h2", title), closeBox(() => void close()));
  const layout = node("div", "", "setup-layout"), nav = node("nav", "", "setup-nav"), content = node("fieldset", "", "setup-content");
  nav.setAttribute("aria-label", t("AutoSetup.sidebarTitle"));
  const navButtons = new Map<EngineSettingsPage, HTMLButtonElement>();
  let active = page, context = ctx;
  const cards = new Map<EngineSettingsPage, SetupCard>();
  const cardContexts = new Map<EngineSettingsPage, SetupContext>();
  const show = (key: EngineSettingsPage, nextContext = context) => {
    if (cards.has(key) && (key === "performance" || key === "acceleration") && nextContext.engineId !== cardContexts.get(key)?.engineId) { cards.get(key)?.dispose?.(); cards.delete(key); }
    context = nextContext; active = key; shownPage = key;
    let item = cards.get(key);
    if (!item) { item = NAV.find((entry) => entry.page === key)!.card(context); cards.set(key, item); cardContexts.set(key, { ...context }); }
    content.replaceChildren(item.element);
    placeFooter(item);
    navButtons.forEach((button, id) => { button.classList.toggle("selected", id === key); if (id === key) button.setAttribute("aria-current", "page"); else button.removeAttribute("aria-current"); });
    update();
    item.reveal?.(context);
  };
  NAV.forEach((entry, k) => {
    if (k > 0 && NAV[k - 1].group !== entry.group) { const sep = node("div", "", "setup-nav-sep"); sep.setAttribute("role", "separator"); nav.append(sep); }
    const button = action(`setup.nav.${entry.page}`, entry.title(), () => show(entry.page));
    navButtons.set(entry.page, button); nav.append(button);
  });
  layout.append(nav, content);
  // The window's foot: the task in progress (one line over a 4px bar, the footer's height kept)
  // and the status line at the start, the buttons at the end. A task is stopped where it started,
  // not here; on another page its line leads back there, the one way past the held navigation.
  // The pages' actions take effect at once, so 关闭 (and the close box, and Escape) ends the
  // window; a page with a draft (引擎列表) adds its status and the buttons that save or drop it.
  const foot = node("div", "", "setup-footer"); foot.dataset.key = "setup.footer";
  const status = node("span", "", "setup-footer-status"); status.setAttribute("role", "status"); status.setAttribute("aria-live", "polite"); status.dataset.key = "setup.status";
  const progress = node("button", "", "setup-progress"); progress.type = "button"; progress.dataset.key = "setup.progress"; progress.hidden = true;
  const progressName = node("strong"), progressStatus = node("span", "", "setup-progress-status"), progressCount = node("span", "", "setup-progress-count");
  const progressRate = node("span", "", "setup-progress-rate"); progressRate.dataset.key = "setup.progress.rate";
  const progressSource = node("span", "", "setup-progress-source"); progressSource.dataset.key = "setup.progress.source";
  const progressText = node("span", "", "setup-progress-text"), bar = node("span", "", "setup-progress-bar"), fill = node("span");
  progressText.append(progressName, progressStatus, progressCount, progressRate, progressSource); bar.append(fill); progress.append(progressText, bar);
  progress.onclick = () => { const line = taskLine(); if (line && line.page !== active) show(line.page); };
  // A download no address delivered: 重试 sends it again from the control that started it (on its
  // page), and 修改下载源 opens 综合设置 at 下载源. Both stand after the status line that says why,
  // until the next task.
  const retry = action("setup.download.retry", product("dlRetry"), () => {
    const origin = recovery?.origin; if (!origin?.op) return;
    recovery = null;
    show(origin.page);
    void resourceCommand(origin.op, origin.key, origin.spot);
  });
  const changeSource = action("setup.download.changeSource", product("dlChangeSource"), () => openSettingsAt("config.download.source", frame.parentElement ?? undefined));
  // The benchmark's line comes from the output 性能优化 gathers, whichever view handler runs
  // first: it is drawn again once that output has taken the view in.
  const unsubscribeOutput = onTuningChange(() => paintProgress());
  // A page's unsaved changes are shown and asked about first; keeping them keeps the window.
  let closing = false;
  const close = async () => {
    if (closing) return;
    closing = true;
    try {
      for (const [key, card] of cards) {
        if (!card.unsaved?.()) continue;
        if (key !== active) show(key);
        if (!(await card.settle!())) return;
      }
      for (const c of cards.values()) c.dispose?.();
      unsubscribeOutput(); observer.disconnect();
      frame.remove(); refreshWindow = null; windowInstance = null; shownPage = null; previous?.focus();
    } finally { closing = false; }
  };
  const closeButton = action("setup.close", t("AutoSetup.close"), close);
  let footRow: HTMLElement | null = null;
  function placeFooter(item: SetupCard) {
    footRow?.remove();
    footRow = footer(foot, { start: [progress, status, retry, changeSource], primary: item.footer?.primary, others: item.footer?.others, cancel: closeButton });
  }
  frame.append(heading, layout, foot);
  function update() {
    const view = state.view; if (view) cards.get(active)?.update(view);
    // A task holds the navigation and says why (openRemoteComputeCenter's
    // rejectOverlappingBackgroundTask). FREE_PAGES are no setup task's: their own entries (Alt+X,
    // the engine menu, the bottom toolbar, function search) still show them and they stay usable.
    const busy = setupBusy(), reason = busy ? t("AutoSetup.taskAlreadyRunning") : "";
    // 存放位置 stays within reach while the folder moves: its 取消 is there.
    navButtons.forEach((b, page) => { b.disabled = busy && !(page === "location" && state.view?.folder.task); b.title = b.disabled ? reason : ""; });
    paintProgress();
    // The window's last outcome gives way to the task running; a page's own status (引擎列表's
    // unsaved changes) stays beside it.
    status.textContent = cards.get(active)?.footer?.status() || (progress.hidden ? footerStatus : "");
    retry.hidden = !recovery?.origin || busy;
    changeSource.hidden = !recovery?.changeSource || busy;
    placeTask();
  }
  function paintProgress() {
    const line = taskLine();
    progress.hidden = !line; if (!line) return;
    progressName.textContent = line.name; progressStatus.textContent = line.object;
    const joined = (text: string, after: boolean) => text && after ? ` · ${text}` : text;
    progressCount.textContent = joined(line.count, !!line.object);
    progressRate.textContent = joined(line.rate, !!(line.object || line.count));
    progressSource.textContent = joined(line.source, !!(line.object || line.count || line.rate));
    progress.classList.toggle("indeterminate", line.fraction == null);
    fill.style.width = line.fraction == null ? "" : `${line.fraction * 100}%`;
    const away = line.page !== active, back = NAV.find((entry) => entry.page === line.page)!.title();
    progress.setAttribute("aria-disabled", String(!away)); progress.tabIndex = away ? 0 : -1;
    progress.title = away ? `${line.full}\n${product("setupTaskGoTo", back)}` : line.full;
    progress.setAttribute("aria-label", progress.title);
  }
  // The running task's place on the page shown: the control that started it (or, for a task
  // started elsewhere, its resource's place) is its 停止; the other controls that start tasks wait.
  // Pages draw themselves again at any time, so this follows each change of the page.
  /** The controls turned into 停止 and what they showed (their accessible name and description
   *  among it), null for a 停止 added to a place. */
  const stops = new Map<HTMLButtonElement, { nodes: Node[]; title: string; name: string | null; description: string | null; disabled: boolean; onclick: HTMLButtonElement["onclick"]; primary: boolean } | null>();
  /** The controls held while a task runs, with their own tooltips; row states and their text. */
  const held = new Map<HTMLButtonElement | HTMLInputElement, string>(), rows = new Map<HTMLElement, string>();
  /** Sets an attribute, or removes it for null. */
  const attribute = (el: HTMLElement, name: string, value: string | null) => { if (value === null) el.removeAttribute(name); else el.setAttribute(name, value); };
  function placeTask() {
    const task = resourceView()?.task ?? null, origin = task ? taskOrigin(task) : undefined;
    const place = task ? `${task.kind}:${taskResources.get(task.id) ?? origin?.resource ?? task.item}` : "";
    // The control that started it: one that starts tasks (a control of the same key that does
    // not, such as the official tab's 刷新, never stands for it), unless it now stands for another
    // resource of the same kind (the weight details follow the selected row); else the resource's
    // own place.
    let at = origin ? content.querySelector<HTMLElement>(`[data-key="${CSS.escape(origin.key)}"]`) : null;
    if (at && !("starts" in at.dataset)) at = null;
    const places = at?.dataset.taskPlace?.split("\n") ?? [];
    if (task && places.some((p) => p.startsWith(`${task.kind}:`)) && !places.includes(place)) at = null;
    if (task && !at) at = [...content.querySelectorAll<HTMLElement>("[data-task-place]")].find((el) => el.dataset.taskPlace!.split("\n").includes(place)) ?? null;
    let stop: HTMLButtonElement | null = null;
    if (at instanceof HTMLButtonElement) stop = at;
    else if (at) {
      stop = at.querySelector<HTMLButtonElement>(":scope > [data-key='setup.taskStop']");
      if (!stop) { stop = node("button"); stop.type = "button"; stop.dataset.key = "setup.taskStop"; stops.set(stop, null); at.append(stop); }
    }
    for (const [el, own] of stops) {
      if (el === stop && el.isConnected) continue;
      stops.delete(el);
      if (!own) el.remove();
      else if (el.isConnected) {
        el.replaceChildren(...own.nodes); el.title = own.title; el.disabled = own.disabled; el.onclick = own.onclick; el.classList.toggle("primary", own.primary);
        attribute(el, "aria-label", own.name); attribute(el, "aria-description", own.description); delete el.dataset.taskStop;
      }
    }
    if (stop && task) {
      const heldTitle = held.get(stop);
      if (heldTitle !== undefined) { held.delete(stop); stop.disabled = false; stop.title = heldTitle; }
      if (!stops.has(stop)) stops.set(stop, { nodes: [...stop.childNodes], title: stop.title, name: stop.getAttribute("aria-label"), description: stop.getAttribute("aria-description"), disabled: stop.disabled, onclick: stop.onclick, primary: stop.classList.contains("primary") });
      const label = stopLabel(origin?.stop ?? kindWord(task.kind));
      if (stop.textContent !== label) {
        stop.replaceChildren(label);
        placedStops.push({ task: task.id, key: stop.dataset.key ?? "", label, page: active }); placedStops.splice(0, placedStops.length - 50);
      }
      // Marked as a 停止 (an icon button takes its label's width, setup.css).
      stop.classList.remove("primary"); stop.onclick = () => { void cancelTask(); }; stop.dataset.taskStop = "";
      // Not stoppable while it stops already; the tooltip says so. A reader hears the 停止 shown
      // and, while it is not available, why.
      stop.disabled = !task.cancellable; stop.title = task.cancellable ? "" : product("setupStopping");
      attribute(stop, "aria-label", label); attribute(stop, "aria-description", stop.title || null);
    }
    // A download's row reads 下载中 N% while the share is known.
    const downloading = task?.kind === "download" ? task : null;
    const share = downloading?.phase === "downloading" && downloading.total ? `${Math.floor(Math.min(1, Number(downloading.bytes) / Number(downloading.total)) * 100)}%` : "";
    for (const el of downloading ? content.querySelectorAll<HTMLElement>("[data-task-progress]") : []) {
      if (el.dataset.taskProgress !== downloading?.item) continue;
      if (!rows.has(el)) rows.set(el, el.textContent ?? "");
      const text = product("setupRowDownloading", share).trim();
      if (el.textContent !== text) el.textContent = text;
    }
    for (const [el, text] of rows) if (!el.isConnected || el.dataset.taskProgress !== downloading?.item) { rows.delete(el); if (el.isConnected) el.textContent = text; }
    const busy = setupBusy();
    if (busy) {
      for (const el of content.querySelectorAll<HTMLButtonElement | HTMLInputElement>("[data-starts]")) {
        if (el === stop || el.disabled || held.has(el)) continue;
        held.set(el, el.title); el.disabled = true; el.title = t("AutoSetup.taskAlreadyRunning");
      }
    }
    for (const [el, title] of held) if (!busy || !el.isConnected) { held.delete(el); if (el.isConnected) { el.disabled = false; el.title = title; } }
  }
  let placing = false;
  const observer = new MutationObserver(() => {
    if (placing) return;
    placing = true; queueMicrotask(() => { placing = false; if (refreshWindow) placeTask(); });
  });
  observer.observe(content, { childList: true, subtree: true });
  // The window keeps its keys from the workbench; Alt+X, the engine list's own key, shows it here.
  frame.addEventListener("keydown", (event) => {
    event.stopPropagation();
    if (event.key === "Escape") { event.preventDefault(); void close(); }
    else if (event.altKey && !event.ctrlKey && !event.shiftKey && !event.metaKey && event.key.toLowerCase() === "x") { event.preventDefault(); windowInstance?.focus("engines", {}); }
  });
  frame.addEventListener("pointerdown", (event) => event.stopPropagation());
  refreshWindow = update;
  windowInstance = {
    async settleEngines() {
      if (closing) return false;
      const card = cards.get("engines");
      if (card?.unsaved?.()) {
        if (active !== "engines") show("engines", {});
        // Saving temporarily makes the whole card inert, including the Add button.
        const origin = document.activeElement;
        if (!(await card.settle!())) return false;
        if (origin instanceof HTMLElement && frame.contains(origin)) origin.focus();
      }
      // Help may have removed the menu item that opened the dialog.
      if (!frame.contains(document.activeElement)) frame.focus();
      return true;
    },
    focus(key, nextContext) {
      frame.focus();
      if (!setupBusy() || FREE_PAGES[key] || state.view?.folder.task && key === "location") show(key, nextContext);
      return active === key;
    },
  };
  document.body.append(frame); show(page); frame.focus();
  // A running task refuses an inspection (its refusal would open a modal message under this
  // window); the task publishes the resources as it goes.
  if (!setupBusy()) await resourceCommand({ type: "Inspect", refresh: false });
  return true;
}
