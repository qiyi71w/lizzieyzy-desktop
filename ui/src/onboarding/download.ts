// 引擎's 下载推荐的引擎和权重: the recommended weight, then the recommended engine package, each a
// background resource task. The weight comes first so that the package's check as it is installed
// (and the CUDA probe a driver may need, which runs on a weight) already has it; a package checked
// without it, or installed before, is checked with this weight before use. Once checked, the pair
// is added and started (no 确认引擎配置), keeping any usable default. The chain belongs
// to the program, not to the guide: closing the guide leaves it running. A failure stops it, is
// shown on 完成 and in 引擎设置's status line, and is not retried; a file on GitHub no address
// delivered also offers to change the download source before 下载并继续 starts the chain again.
import { registerViewHandler, run } from "../app";
import type { Asset, DownloadSourceInfo, DownloadSwitchNotice, Model, ResourceCommand, ResourceEngineChoice, ResourceOutcome, ResourceResult } from "../contract/generated";
import { diagnosisText } from "../engine/diagnosis";
import { recentSwitch, transferText } from "../downloadProgress";
import { product } from "../i18n";
import { currentPackage, guideCommand, packageTarget, resourceView, setupStatus, setupVerified, taskResource } from "../setup/dialog";
import { outcomeText } from "../setup/outcome";
import { packageTitle, validationText } from "../setup/packages";
import { resourceText, size } from "../setup/setupText";

export type DownloadPhase = "package" | "model" | "check" | "apply" | "done" | "failed";

export interface DownloadState {
  phase: DownloadPhase;
  /** The package as its row names it, and the weight's family. */
  packageName: string;
  modelName: string;
  /** Why it stopped (phase "failed"). */
  reason: string;
  /** It stopped on a download of a file on GitHub that no address delivered: changing the
   *  download source may help. */
  changeSource: boolean;
  /** The running task's bytes, while one downloads, and what the core measured of its transfer. */
  bytes: number;
  total: number | null;
  transfer: { task: number; source?: DownloadSourceInfo; bytesPerSec?: number; etaSecs?: number; switched?: DownloadSwitchNotice } | null;
}

let chain: { asset: Asset; model: Model; weight?: string; task: number | null; state: DownloadState } | null = null;
const listeners = new Set<() => void>();

export function downloadState(): DownloadState | null {
  return chain?.state ?? null;
}

export function downloadRunning(): boolean {
  return !!chain && chain.state.phase !== "done" && chain.state.phase !== "failed";
}

/** What the running chain does, in a sentence. */
export function runningText({ phase, packageName, modelName }: DownloadState): string {
  return phase === "check" || phase === "apply" ? product("obTaskCheck") : product("obDownloadRunning", packageName, modelName);
}

/** Calls `listener` whenever the chain moves; returns its removal. */
export function onDownloadChange(listener: () => void): () => void {
  listeners.add(listener);
  return () => listeners.delete(listener);
}

function changed(): void {
  for (const listener of listeners) listener();
}

function fail(reason: string, changeSource = false): void {
  if (!chain) return;
  chain.task = null;
  chain.state = { ...chain.state, phase: "failed", reason, changeSource, transfer: null };
  // 引擎设置 says it too (its status line), as for its own tasks.
  setupStatus(product("obDownloadFailed", reason));
  changed();
}

/** One resource command, its result or why it was refused. */
async function resource(op: ResourceCommand): Promise<ResourceResult | string> {
  const result = await run({ type: "Resource", op });
  if (result?.type === "Refused") return resourceText(result.message_key);
  if (result?.type !== "Resource") return resourceText("AutoSetup.failed");
  return result.result.type === "Refused" ? resourceText(result.result.message_key) : result.result;
}

/** Starts the background task of `phase`; its completion arrives in a later view. */
async function startTask(phase: DownloadPhase, op: ResourceCommand): Promise<void> {
  if (!chain) return;
  chain.state = { ...chain.state, phase, bytes: 0, total: null, transfer: null };
  changed();
  const result = await guideCommand(() => resource(op));
  if (!chain) return;
  if (typeof result === "string") fail(result);
  else if (result.type === "Started") {
    chain.task = result.task;
    // A check's task names no package: 引擎设置 stops it at the checked package's row.
    if (op.type === "Verify") taskResource(result.task, op.target.assetId);
    // A task that ended before the answer that started it: its outcome is already in the view.
    const ended = resourceView()?.lastOutcome;
    if (ended?.task === result.task) settle(ended);
  } else fail(resourceText("AutoSetup.failed"));
}

/** The engine choice and weight of the downloaded pair, once both are installed. */
function target(): { engine: ResourceEngineChoice; weight: string } | null {
  const r = resourceView();
  if (!r || !chain) return null;
  const installed = currentPackage(r, chain.asset.id);
  const engine = installed && packageTarget(installed);
  const weight = chain.weight;
  return engine && weight ? { engine, weight } : null;
}

/** Advance only after this chain's download or check has succeeded for the selected model. */
async function next(): Promise<void> {
  const r = resourceView();
  if (!chain || !r) return;
  const phase = chain.state.phase;
  if (phase === "model") {
    const weight = r.modelPresence[chain.model.id]?.path;
    if (!weight || r.gomokuWeights.includes(weight)) return fail(resourceText("AutoSetup.setupInvalid"));
    chain.weight = weight;
    if (!currentPackage(r, chain.asset.id)) return startTask("package", {
      type: "Download", item: { type: "Package", asset: chain.asset.id, confirmed: true, backend: null, weight },
    });
    const pair = target();
    if (!pair) return fail(resourceText("AutoSetup.failed"));
    return startTask("check", { type: "Verify", target: pair.engine, weight });
  }
  const pair = target();
  if (!pair) return fail(resourceText("AutoSetup.failed"));
  if (phase !== "package" && phase !== "check") return;
  if (!setupVerified(pair.engine)) {
    const checked = r.verificationExecutable === pair.engine.executable ? r.verification : null;
    return fail(checked?.diagnosis ? diagnosisText(checked.diagnosis) : validationText(checked?.status ?? "START_FAILED"));
  }
  chain.state = { ...chain.state, phase: "apply" };
  changed();
  // The plan and its application directly: the guide's choice is the confirmation.
  const plan = await resource({ type: "PlanSetup", engine: { ...pair.engine, updateProfileId: null }, weight: pair.weight, scope: "Engine" });
  if (!chain) return;
  if (typeof plan === "string" || plan.type !== "Plan") return fail(typeof plan === "string" ? plan : resourceText("AutoSetup.failed"));
  const applied = await resource({ type: "ApplySetup", plan: plan.plan.id, make_default: false, switch_now: true, name: null });
  if (!chain) return;
  if (typeof applied === "string" || applied.type !== "Done") return fail(typeof applied === "string" ? applied : resourceText("AutoSetup.failed"));
  chain.state = { ...chain.state, phase: "done" };
  setupStatus(product("obDownloadDone"));
  changed();
}

let folder: string | null = null;
registerViewHandler((view) => {
  // What an ended chain left is in the folder used before.
  if (view.folder.path !== folder) {
    folder = view.folder.path;
    if (chain && !downloadRunning()) {
      chain = null;
      changed();
    }
  }
  if (!chain || chain.task === null) return;
  const r = view.resources;
  const task = r?.task;
  if (task?.id === chain.task) {
    const transfer = task.phase === "downloading" ? { task: task.id, source: task.source, bytesPerSec: task.bytesPerSec, etaSecs: task.etaSecs, switched: task.switched } : null;
    chain.state = { ...chain.state, bytes: Number(task.bytes), total: task.total === null ? null : Number(task.total), transfer };
    changed();
  }
  const outcome = r?.lastOutcome;
  if (outcome?.task === chain.task) settle(outcome);
});

/** The chain's current task ended: the next phase, or the failure it stopped on. */
function settle(outcome: ResourceOutcome): void {
  if (!chain) return;
  chain.task = null;
  if (outcome.status === "done") void next();
  else if (outcome.status === "cancelled") fail(outcomeText(outcome, product("obDownloadStopped")));
  else fail(outcomeText(outcome), outcome.followsDownloadSource);
}

/** The recommended package and weight for this computer, with the size of what is not in the
 *  folder yet (`present`: both are); else why there is none. */
export function recommendedDownload(): { asset: Asset; model: Model; packageName: string; modelName: string; size: string; present: boolean } | { reason: string } {
  const r = resourceView();
  if (!r || r.detecting || !r.machine) return { reason: product("obDownloadDetecting") };
  const option = r.recommendation?.packages.find((p) => p.recommended);
  const asset = option && r.packages.find((a) => a.id === option.assetId);
  if (!asset) return { reason: r.recommendation?.packages.length ? product("setupNoEligible") : product("obDownloadNoPackage") };
  const card = r.recommendation?.models.find((m) => m.isDefault);
  const model = card && r.models.find((m) => m.id === card.id);
  if (!model) return { reason: product("obDownloadNoModel") };
  const needed = (currentPackage(r, asset.id) ? 0 : asset.sizeBytes) + (r.modelPresence[model.id]?.path ? 0 : model.sizeBytes);
  return { asset, model, packageName: packageTitle(asset, r.packages), modelName: model.displayFamily, size: size(needed), present: needed === 0 };
}

/** Starts the chain for the recommended pair; one that already runs is left as it is. */
export function startRecommendedDownload(asset: Asset, model: Model, packageName: string, modelName: string): void {
  if (downloadRunning()) return;
  chain = { asset, model, task: null, state: { phase: "model", packageName, modelName, reason: "", changeSource: false, bytes: 0, total: null, transfer: null } };
  const r = resourceView();
  if (r?.modelPresence[model.id]?.path) void next();
  else void startTask("model", { type: "Download", item: { type: "Model", model: model.id } });
}

/** The footer's line while the chain runs: what downloads or what is done, its bytes, and the
 *  transfer's speed, time left and source (or, for a moment, the source it switched to). */
export function downloadTask(): { text: string; bytes: number; total: number | null; rate: string; source: string } | null {
  const s = chain?.state;
  if (!s) return null;
  const transfer = s.transfer && transferText(s.transfer);
  const switched = s.transfer && recentSwitch(`resource:${s.transfer.task}`, s.transfer.switched, changed);
  const rate = [transfer?.speed, transfer?.remaining].filter(Boolean).join(" · "), source = switched || (transfer?.source ?? "");
  switch (s.phase) {
    case "package": return { text: product("obTaskPackage", s.packageName), bytes: s.bytes, total: s.total, rate, source };
    case "model": return { text: product("obTaskModel", s.modelName), bytes: s.bytes, total: s.total, rate, source };
    case "check": return { text: product("obTaskCheck"), bytes: 0, total: null, rate: "", source: "" };
    case "apply": return { text: product("obTaskApply"), bytes: 0, total: null, rate: "", source: "" };
    default: return null;
  }
}

/** Bytes as "412 / 1,086 MB". */
export function byteProgress(bytes: number, total: number | null): string {
  return total ? `${size(bytes)} / ${size(total)}` : size(bytes);
}
