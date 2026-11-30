// 引擎设置: one non-modal window whose pages are the engine's setup (KataGoAutoSetupDialog's cards and
// what joins them); Rust owns acquisition and profiles.
import { registerViewHandler, run, state } from "../app";
import type { Asset, ExperimentalBackend, InstalledPackage, OfficialWeightView, ResourceCommand, ResourceEngineChoice, ResourcePlanView, ResourceResult, ResourcesView, TuningView } from "../contract/generated";
import { ask, closeBox, message } from "../dialogs";
import { footer } from "../engine/controls";
import { diagnosisText } from "../engine/diagnosis";
import { product, registerProduct, t } from "../i18n";
import { tuningText } from "../engine/tuningText";
import { messageText } from "../errorText";
import type { SetupCard, SetupContext } from "./card";
import { overviewCard } from "./overview";
import { backendLabel, packagesCard, packageTitle } from "./packages";
import { weightsCard } from "./weights";
import { accelerationCard } from "./acceleration";
import { benchmarkOutput, onTuningChange, performanceCard } from "./performance";
import { action, javaFormat, node, resourceText, row, size } from "./setupText";
import "./setup.css";
import { remoteComputeCard } from "../cloud/center";
import { engineListCard } from "../engine/catalog";

let resources: ResourcesView | null = null;
let officialWeights: OfficialWeightView[] | null = null;
let tuning: TuningView | null = null;
let refreshWindow: (() => void) | null = null;
let windowInstance: { focus(page: EngineSettingsPage, ctx: SetupContext): void } | null = null;
let footerStatus = "";
const seenOutcomes = new Set<string>();
export function resourceView(): ResourcesView | null { return resources ?? state.view?.resources ?? null; }
/** 权重管理's official table; a view carries it only when it changed, so the last one stays. */
export function officialWeightRows(): OfficialWeightView[] { return officialWeights ?? state.view?.official_weights ?? []; }
export function setupBusy(): boolean { return !!resourceView()?.task || !!tuning?.task || !!resourceView()?.detecting; }
export function setupStatus(text: string): void { footerStatus = text; refreshWindow?.(); }
/** A page's own footer state changed (引擎列表's draft). */
export function refreshEngineSettings(): void { refreshWindow?.(); }
/** Rust task phases; the downloaded item is a catalog/asset identifier and stays as is. */
function phaseText(phase: string): string {
  switch (phase) {
    case "detecting": return product("setupPhaseDetecting");
    case "downloading": return product("setupPhaseDownloading");
    case "verifying": return product("setupPhaseVerifying");
    case "installing": return product("setupPhaseInstalling");
    case "cancelling": return t("AutoSetup.cancelling");
    default: return phase;
  }
}

registerViewHandler((view) => {
  if (view.resources) resources = view.resources;
  if (view.official_weights) officialWeights = view.official_weights;
  if (view.tuning) tuning = view.tuning;
  const outcome = view.resources?.lastOutcome;
  if (outcome) {
    const id = `resource:${outcome.task}:${outcome.status}`;
    if (!seenOutcomes.has(id)) {
      seenOutcomes.add(id);
      // A packaged engine the check refused reads as that explanation, as in the failure window.
      const text = outcome.diagnosis ? diagnosisText(outcome.diagnosis) : resourceText(outcome.messageKey);
      footerStatus = outcome.diagnosis ? text : text.includes("%s") ? javaFormat(text, outcome.detail) : `${text}${outcome.detail ? `\n${outcome.detail}` : ""}`;
      if (outcome.status === "failed") void message(t("AutoSetup.failed"), footerStatus, "error");
    }
  }
  const benchmark = view.tuning?.outcome;
  if (benchmark) {
    const id = `tuning:${benchmark.taskId}:${benchmark.key}`;
    if (!seenOutcomes.has(id)) { seenOutcomes.add(id); footerStatus = `${tuningText(benchmark.key)}${benchmark.detail ? `\n${messageText(benchmark.detail)}` : ""}`; }
  }
  refreshWindow?.();
});

/** Also handles immediate refusals and profile previews; background completions arrive in the view. */
export async function resourceCommand(op: ResourceCommand): Promise<ResourceResult | null> {
  const result = await run({ type: "Resource", op });
  if (!result) { setupStatus(t("AutoSetup.failed")); return null; }
  if (result.type === "Refused") { setupStatus(resourceText(result.message_key)); return null; }
  if (result.type !== "Resource") return null;
  const r = result.result;
  if (r.type === "Refused") {
    setupStatus(resourceText(r.message_key));
    await message(t("AutoSetup.failed"), resourceText(r.message_key), "warning");
  } else if (r.type === "Plan") await confirmSetup(r.plan);
  else if (r.type === "Verified") {
    const keys = { ACTIVE: "AutoSetup.validationRunning", VALID: "AutoSetup.validationPassed", TIMED_OUT: "AutoSetup.validationTimedOut", WRONG_ARCHITECTURE: "AutoSetup.validationWrongArchitecture", MISSING_DEPENDENCY: "AutoSetup.validationMissingDependency", START_FAILED: "AutoSetup.validationStartFailed" };
    setupStatus(`${resourceText(keys[r.validation.status])}${r.validation.detail ? `\n${r.validation.detail}` : ""}`);
    if (r.validation.status !== "VALID" && r.validation.status !== "ACTIVE") await message(t("AutoSetup.engineValidation"), footerStatus, "error");
  }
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
  const matches = r.verificationExecutable === target.executable;
  if (matches && r.cudaProbe?.passed === false) return false;
  const foreground = state.view?.engine.foreground;
  if (r.currentSetup.executable === target.executable && r.currentSetup.discoverySource === "foreground" && foreground?.ready && foreground.katago) return true;
  return matches && (r.verification?.status === "VALID" || r.verification?.status === "ACTIVE");
}
/** The current setup works: its engine runs in the foreground, or its last check passed. */
export function setupHealthy(): boolean {
  const r = resourceView(); if (!r) return false;
  const s = r.currentSetup, foreground = state.view?.engine.foreground;
  if (foreground?.ready && s.discoverySource === "foreground") return true;
  const checked = r.verificationExecutable === (s.executable ?? r.chosenEngine?.executable) ? r.verification : null;
  return checked?.status === "VALID" || checked?.status === "ACTIVE";
}
export function currentTarget(): ResourceEngineChoice | null {
  const r = resourceView(); if (!r) return null;
  const s = r.currentSetup;
  if (!s.executable || !s.config) return r.chosenEngine ? { ...r.chosenEngine, updateProfileId: null } : null;
  const installed = r.inventory.packages.find((p) => p.executable === s.executable);
  return { assetId: installed?.receipt.assetId ?? "local", executable: s.executable, config: s.config, backend: installed?.receipt.experimentalBackend ?? null, updateProfileId: null };
}

/** The user chooses a managed target (or addition) before Rust captures the exact proposed change. */
export async function planSetup(target: ResourceEngineChoice, weight?: string): Promise<void> {
  const r = resourceView(); if (!r || setupBusy()) return;
  const body = node("div", "", "setup-plan"); body.append(node("p", product("setupSelect")));
  const weights = node("select"); weights.dataset.key = "setup.plan.weight";
  const candidates = new Set(r.inventory.weights.map((w) => w.path));
  if (r.currentSetup.weight) candidates.add(r.currentSetup.weight);
  if (r.chosenWeight) candidates.add(r.chosenWeight);
  if (weight) candidates.add(weight);
  for (const path of candidates) { const o = node("option", path); o.value = path; weights.append(o); }
  if (!candidates.size) { await message(t("AutoSetup.title"), t("AutoSetup.needWeight"), "warning"); return; }
  weights.value = weight ?? r.chosenWeight ?? r.currentSetup.weight ?? [...candidates][0];
  const profile = node("select"); profile.dataset.key = "setup.plan.profile";
  const add = node("option", product("setupNewProfile")); add.value = ""; profile.append(add);
  for (const p of state.view?.settings.engine.engines ?? []) {
    if (!p.managed || p.managed.command !== p.command) continue;
    const option = node("option", `${product("setupUpdateProfile")}: ${p.name}`); option.value = p.id; profile.append(option);
  }
  const weightLabel = node("label", t("AutoSetup.localWeight")); weightLabel.append(weights);
  const profileLabel = node("label", product("setupTargetProfile")); profileLabel.append(profile);
  body.append(weightLabel, profileLabel);
  if (await ask(product("setupPlanTitle"), body, t("AutoSetup.autoSetup"), product("cancel"), true)) {
    await resourceCommand({ type: "PlanSetup", engine: { ...target, updateProfileId: profile.value || null }, weight: weights.value });
  }
}
async function confirmSetup(plan: ResourcePlanView): Promise<void> {
  const body = node("div", "", "setup-plan");
  body.append(node("strong", product(plan.replacesProfileId ? "setupUpdateProfile" : "setupNewProfile")));
  row(body, product("setupName"), plan.name); row(body, product("setupCommand"), plan.command);
  const makeDefault = node("input"); makeDefault.type = "checkbox"; makeDefault.checked = plan.isDefault; makeDefault.dataset.key = "setup.plan.default";
  const switchNow = node("input"); switchNow.type = "checkbox"; switchNow.checked = false; switchNow.dataset.key = "setup.plan.switch";
  const defaultLabel = node("label"); defaultLabel.append(makeDefault, product("setupMakeDefault"));
  const switchLabel = node("label"); switchLabel.append(switchNow, product("setupSwitchNow")); body.append(defaultLabel, switchLabel);
  if (await ask(product("setupPlanTitle"), body, t("AutoSetup.autoSetup"), product("cancel"), true)) {
    await resourceCommand({ type: "ApplySetup", plan: plan.id, make_default: makeDefault.checked, switch_now: switchNow.checked });
  }
}
export async function downloadPackage(asset: Asset, backend: ResourceEngineChoice["backend"] = null): Promise<void> {
  if (setupBusy()) return;
  const r = resourceView(), name = backend ? backendLabel(backend) : r ? packageTitle(asset, r.packages) : asset.id;
  const text = asset.releaseTier === "experimental"
    ? javaFormat(t("AutoSetup.experimentalBackendConfirm"), name, size(asset.sizeBytes))
    : product("setupDownloadConfirm", name, size(asset.sizeBytes));
  const body = node("p", text);
  if (await ask(t("AutoSetup.title"), body, t("AutoSetup.downloadShort"), product("cancel"), true)) {
    await resourceCommand({ type: "Download", item: { type: "Package", asset: asset.id, confirmed: true, backend } });
  }
}

registerProduct({
  ZhCn: { engineSettingsTitle: "引擎设置" },
  ZhTw: { engineSettingsTitle: "引擎設定" },
  EnUs: { engineSettingsTitle: "Engine Settings" },
  JaJp: { engineSettingsTitle: "エンジン設定" },
  KoKr: { engineSettingsTitle: "엔진 설정" },
  ThTh: { engineSettingsTitle: "การตั้งค่าเอนจิน" },
});

/** The window's pages in order, a hairline between groups. Adding a page is one entry here; its
 *  key is then a page the opener takes. */
const NAV = [
  { group: "engines", page: "overview", title: () => t("AutoSetup.navOverview"), card: overviewCard },
  { group: "engines", page: "engines", title: () => t("AutoSetup.navEngineList"), card: engineListCard },
  { group: "resources", page: "packages", title: () => t("AutoSetup.navPackages"), card: packagesCard },
  { group: "resources", page: "weights", title: () => t("AutoSetup.navWeights"), card: weightsCard },
  { group: "resources", page: "acceleration", title: () => t("AutoSetup.navAcceleration"), card: accelerationCard },
  { group: "resources", page: "performance", title: () => t("AutoSetup.navBenchmark"), card: performanceCard },
  { group: "remote", page: "remote", title: () => t("Menu.remoteCompute"), card: remoteComputeCard },
] as const;

/** A page of the 引擎设置 window. */
export type EngineSettingsPage = (typeof NAV)[number]["page"];

/** Opens the 引擎设置 window at `page`, or brings the open one forward and shows `page` there (not
 *  while a task runs, which holds the navigation, except for 远程算力); `ctx.packageId` brings that
 *  package's row into view on the packages page, `ctx.engineId` selects that entry on the engine
 *  list. */
export async function openEngineSettings(page: EngineSettingsPage = "overview", ctx: SetupContext = {}): Promise<void> {
  if (windowInstance) { windowInstance.focus(page, ctx); return; }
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
    context = nextContext; active = key;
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
  // The window's foot: the task in progress over the status line and the buttons. The pages'
  // actions take effect at once, so 关闭 (and the close box, and Escape) ends the window; a page
  // with a draft (引擎列表) adds its status and the buttons that save or drop it while it shows.
  // 停止 ends a task, not the window.
  const foot = node("div", "", "setup-footer");
  const progressTitle = node("strong", t("AutoSetup.progressTitle")), progress = node("progress"), progressStatus = node("span", "", "setup-progress-status"), status = node("span", "", "setup-footer-status"); status.setAttribute("role", "status"); status.setAttribute("aria-live", "polite"); status.dataset.key = "setup.status";
  const progressBox = node("div", "", "setup-progress"); progressBox.append(progressTitle, progressStatus, progress);
  const stop = action("setup.stop", t("AutoSetup.stopDownload"), async () => {
    const task = resourceView()?.task;
    if (task?.cancellable) await resourceCommand({ type: "CancelTask", task: task.id });
    else if (tuning?.task) await run({ type: "Tuning", op: { type: "StopBenchmark" } });
  });
  // The footer's benchmark line comes from the output 性能优化 gathers, whichever view handler
  // runs first: it is set again once that output has taken the view in.
  const unsubscribeOutput = onTuningChange(() => { if (!resourceView()?.task) showLatestLine(); });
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
      unsubscribeOutput();
      frame.remove(); refreshWindow = null; windowInstance = null; previous?.focus();
    } finally { closing = false; }
  };
  const closeButton = action("setup.close", t("AutoSetup.close"), close);
  foot.append(progressBox);
  let footRow: HTMLElement | null = null;
  function placeFooter(item: SetupCard) {
    footRow?.remove();
    footRow = footer(foot, { start: [stop, status], primary: item.footer?.primary, others: item.footer?.others, cancel: closeButton });
  }
  frame.append(heading, layout, foot);
  function update() {
    const view = state.view; if (view) cards.get(active)?.update(view);
    // A task holds the navigation and says why (openRemoteComputeCenter's
    // rejectOverlappingBackgroundTask). 远程算力 is no setup task: its own entries (the engine
    // menu, the bottom toolbar, function search) still show it and it stays usable meanwhile, as
    // Java's separate center did.
    const busy = setupBusy(), reason = busy ? t("AutoSetup.taskAlreadyRunning") : "";
    navButtons.forEach((b) => { b.disabled = busy; b.title = reason; });
    // A disabled fieldset preserves each card's own prerequisite/future-ticket disabled states.
    content.disabled = busy && active !== "remote";
    const task = resourceView()?.task, benchmark = tuning?.task;
    stop.textContent = benchmark ? t("AutoSetup.stopBenchmark") : t("AutoSetup.stopDownload");
    stop.disabled = task ? !task.cancellable : !benchmark || benchmark.cancelling;
    progressBox.hidden = !task && !benchmark;
    // A package download names the hardware the package is for, as its row does.
    const downloaded = task?.kind === "download" ? resourceView()?.packages.find((a) => a.id === task.item) : undefined;
    const item = downloaded ? packageTitle(downloaded, resourceView()?.packages ?? []) : task?.kind === "download" ? task.item : "";
    if (task) progressStatus.textContent = [item, phaseText(task.phase), size(task.bytes) + (task.total ? ` / ${size(task.total)}` : "")].filter(Boolean).join(" · ");
    else showLatestLine();
    progressStatus.title = progressStatus.textContent;
    if (task?.total) { progress.max = Number(task.total); progress.value = Number(task.bytes); }
    else if (benchmark) { progress.max = 1000; progress.value = benchmark.permille; }
    else progress.removeAttribute("value");
    status.textContent = cards.get(active)?.footer?.status() || footerStatus;
  }
  /** A benchmark shows its latest output line in the footer; the whole output is on 性能优化. */
  function showLatestLine() {
    const output = benchmarkOutput(), benchmark = tuning?.task;
    progressStatus.textContent = benchmark && output.taskId === benchmark.id ? output.lines.at(-1) ?? "" : "";
    progressStatus.title = progressStatus.textContent;
  }
  // The window keeps its keys from the workbench; Alt+X, the engine list's own key, shows it here.
  frame.addEventListener("keydown", (event) => {
    event.stopPropagation();
    if (event.key === "Escape") { event.preventDefault(); void close(); }
    else if (event.altKey && !event.ctrlKey && !event.shiftKey && !event.metaKey && event.key.toLowerCase() === "x") { event.preventDefault(); windowInstance?.focus("engines", {}); }
  });
  frame.addEventListener("pointerdown", (event) => event.stopPropagation());
  refreshWindow = update;
  windowInstance = { focus(key, nextContext) { frame.focus(); if (!setupBusy() || key === "remote") show(key, nextContext); } };
  document.body.append(frame); show(page); frame.focus();
  await resourceCommand({ type: "Inspect", refresh: false });
}
