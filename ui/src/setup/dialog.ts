// 引擎设置: one non-modal window whose pages are the engine's setup (KataGoAutoSetupDialog's cards and
// what joins them); Rust owns acquisition and profiles.
import { registerViewHandler, run, state } from "../app";
import type { Asset, ExperimentalBackend, InstalledPackage, OfficialWeightView, ResourceCommand, ResourceEngineChoice, ResourcePlanView, ResourceResult, ResourcesView, SetupScope, TuningView } from "../contract/generated";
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
let windowInstance: { focus(page: EngineSettingsPage, ctx: SetupContext): boolean } | null = null;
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
/** 使用此权重's last resort when nothing above can run a setup: the engine in use, a local KataGo
 *  naming -model but no -config. Updating its profile changes only -model, so no config is needed;
 *  without one a new profile cannot be generated, and the confirmation does not offer it. */
export function weightOnlyTarget(): ResourceEngineChoice | null {
  const r = resourceView(); if (!r) return null;
  const s = r.currentSetup;
  if (!s.executable || !s.weight || !r.setupTargets.some((p) => p.profileId === s.profileId)) return null;
  return { assetId: "local", executable: s.executable, config: "", backend: null, updateProfileId: null };
}

/** The user chooses the weight and the profile to add or update before Rust captures the exact
 *  change. `scope` is what an update changes: 使用此权重 only the weights, 使用此配置… the engine. */
export async function planSetup(target: ResourceEngineChoice, scope: SetupScope, weight?: string): Promise<void> {
  const r = resourceView(); if (!r || setupBusy()) return;
  const body = node("div", "", "setup-plan"); body.append(node("p", product("setupPlanIntro")));
  const weights = node("select"); weights.dataset.key = "setup.plan.weight";
  const candidates = new Set(r.inventory.weights.map((w) => w.path));
  if (r.currentSetup.weight) candidates.add(r.currentSetup.weight);
  if (r.chosenWeight) candidates.add(r.chosenWeight);
  if (weight) candidates.add(weight);
  for (const path of candidates) { const o = node("option", path); o.value = path; weights.append(o); }
  if (!candidates.size) { await message(t("AutoSetup.title"), t("AutoSetup.needWeight"), "warning"); return; }
  weights.value = weight ?? r.chosenWeight ?? r.currentSetup.weight ?? [...candidates][0];
  // The list shows a path's start; the whole one is the tooltip.
  weights.title = weights.value; weights.onchange = () => { weights.title = weights.value; };
  // Rust lists the profiles a setup may update: managed ones by ownership, and local KataGo
  // engines whose command names their weights.
  const profile = node("select"); profile.dataset.key = "setup.plan.profile";
  if (target.config) { const add = node("option", product("setupNewProfile")); add.value = ""; profile.append(add); }
  for (const p of r.setupTargets) {
    const option = node("option", product(p.kind === "Managed" ? "setupUpdateManagedNamed" : "setupUpdateLocalNamed", p.name)); option.value = p.profileId; profile.append(option);
  }
  if (!target.config && r.currentSetup.profileId) profile.value = r.currentSetup.profileId;
  const weightLabel = node("label", product("setupPlanWeight")); weightLabel.append(weights);
  const profileLabel = node("label", product("setupTargetProfile")); profileLabel.append(profile);
  body.append(weightLabel, profileLabel);
  if (await ask(product("setupPlanTitle"), body, t("AutoSetup.autoSetup"), product("cancel"))) {
    await resourceCommand({ type: "PlanSetup", engine: { ...target, updateProfileId: profile.value || null }, weight: weights.value, scope });
  }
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

// 确认引擎配置: the choice of profile, the before / after commands and why a plan was refused.
registerProduct({
  ZhCn: {
    setupPlanIntro: "选择权重和引擎配置。更新已有配置时，下一步会列出改前和改后的命令，确认后才保存。",
    setupUpdateManagedNamed: "更新托管引擎配置：{0}", setupUpdateLocalNamed: "更新引擎配置：{0}", setupUpdateLocal: "更新引擎配置",
    setupPlanWeight: "权重", setupCommandBefore: "改前命令", setupCommandAfter: "改后命令",
    setupTargetGone: "所选的引擎配置已被删除，或已改成不能在这里更新的引擎，没有作任何修改。请重新选择。",
    setupCommandFileMissing: "所选引擎的命令里找不到要替换的 -model 或 -config（或同一项写了不止一次），没有作任何修改。可以改为新增托管引擎配置。",
    setupCommandUnquotable: "所选路径同时含有单引号和双引号，命令写不进去，没有作任何修改。请换一个文件夹里的文件。",
    setupVersionUnknown: "这个权重需要 KataGo 1.17 或更高版本，所选引擎的版本还不知道，没有作任何修改。请先切换到这个引擎，等它启动后再试。",
    setupEngineUnchecked: "还不知道所选引擎能否启动，没有作任何修改。请先在引擎包页检查这个引擎，或改为更新已有的引擎配置。",
  },
  ZhTw: {
    setupPlanIntro: "選擇權重和引擎設定。更新既有設定時，下一步會列出修改前和修改後的命令，確認後才儲存。",
    setupUpdateManagedNamed: "更新託管引擎設定：{0}", setupUpdateLocalNamed: "更新引擎設定：{0}", setupUpdateLocal: "更新引擎設定",
    setupPlanWeight: "權重", setupCommandBefore: "修改前命令", setupCommandAfter: "修改後命令",
    setupTargetGone: "所選的引擎設定已被刪除，或已改成無法在這裡更新的引擎，沒有做任何修改。請重新選擇。",
    setupCommandFileMissing: "所選引擎的命令裡找不到要取代的 -model 或 -config（或同一項寫了不只一次），沒有做任何修改。可以改為新增託管引擎設定。",
    setupCommandUnquotable: "所選路徑同時含有單引號和雙引號，命令寫不進去，沒有做任何修改。請改選其他資料夾裡的檔案。",
    setupVersionUnknown: "這個權重需要 KataGo 1.17 或更新版本，所選引擎的版本還不知道，沒有做任何修改。請先切換到這個引擎，等它啟動後再試。",
    setupEngineUnchecked: "還不知道所選引擎能否啟動，沒有做任何修改。請先在引擎套件頁檢查這個引擎，或改為更新既有的引擎設定。",
  },
  EnUs: {
    setupPlanIntro: "Choose the weight and the engine profile. When you update an existing profile, the next step shows its command before and after; nothing is saved until you confirm.",
    setupUpdateManagedNamed: "Update managed profile: {0}", setupUpdateLocalNamed: "Update profile: {0}", setupUpdateLocal: "Update engine profile",
    setupPlanWeight: "Weight", setupCommandBefore: "Current command", setupCommandAfter: "New command",
    setupTargetGone: "The chosen profile was removed or changed to an engine that can't be updated here. Nothing was changed; choose again.",
    setupCommandFileMissing: "The chosen engine's command doesn't name a single -model or -config to replace. Nothing was changed; you can add a new managed profile instead.",
    setupCommandUnquotable: "The chosen path has both single and double quotes, which the command can't hold. Nothing was changed; choose a file in another folder.",
    setupVersionUnknown: "This weight needs KataGo 1.17 or later, and the chosen engine's version isn't known yet. Nothing was changed; switch to that engine, let it start, then try again.",
    setupEngineUnchecked: "The chosen engine hasn't been checked to see that it starts. Nothing was changed; check it on the Engine packages page first, or update an existing profile instead.",
  },
  JaJp: {
    setupPlanIntro: "ウェイトとエンジンプロファイルを選択してください。既存のプロファイルを更新する場合は、次の画面で変更前と変更後のコマンドを表示し、確認するまで保存しません。",
    setupUpdateManagedNamed: "管理対象プロファイルを更新：{0}", setupUpdateLocalNamed: "プロファイルを更新：{0}", setupUpdateLocal: "エンジンプロファイルを更新",
    setupPlanWeight: "ウェイト", setupCommandBefore: "変更前のコマンド", setupCommandAfter: "変更後のコマンド",
    setupTargetGone: "選択したプロファイルは削除されたか、ここでは更新できないエンジンに変更されました。何も変更していません。もう一度選択してください。",
    setupCommandFileMissing: "選択したエンジンのコマンドに、置き換える -model または -config が 1 つだけ含まれていません。何も変更していません。代わりに新しい管理対象プロファイルを追加できます。",
    setupCommandUnquotable: "選んだパスにシングルクォートとダブルクォートの両方が含まれていて、コマンドに書き込めません。何も変更していません。別のフォルダーのファイルを選んでください。",
    setupVersionUnknown: "このウェイトには KataGo 1.17 以降が必要ですが、選択したエンジンのバージョンがまだわかりません。何も変更していません。そのエンジンに切り替えて起動してから、もう一度お試しください。",
    setupEngineUnchecked: "選択したエンジンが起動できるかまだ確認していません。何も変更していません。先にエンジンパッケージで確認するか、既存のプロファイルを更新してください。",
  },
  KoKr: {
    setupPlanIntro: "가중치와 엔진 프로필을 선택하세요. 기존 프로필을 업데이트하면 다음 단계에서 변경 전후의 명령을 보여 주며, 확인하기 전에는 저장하지 않습니다.",
    setupUpdateManagedNamed: "관리형 엔진 프로필 업데이트: {0}", setupUpdateLocalNamed: "엔진 프로필 업데이트: {0}", setupUpdateLocal: "엔진 프로필 업데이트",
    setupPlanWeight: "가중치", setupCommandBefore: "변경 전 명령", setupCommandAfter: "변경 후 명령",
    setupTargetGone: "선택한 프로필이 삭제되었거나 여기서 업데이트할 수 없는 엔진으로 바뀌었습니다. 아무것도 변경하지 않았습니다. 다시 선택하세요.",
    setupCommandFileMissing: "선택한 엔진의 명령에 바꿀 -model 또는 -config가 하나만 있지 않습니다. 아무것도 변경하지 않았습니다. 대신 새 관리형 프로필을 추가할 수 있습니다.",
    setupCommandUnquotable: "선택한 경로에 작은따옴표와 큰따옴표가 모두 있어 명령에 넣을 수 없습니다. 아무것도 변경하지 않았습니다. 다른 폴더의 파일을 선택하세요.",
    setupVersionUnknown: "이 가중치는 KataGo 1.17 이상이 필요하지만 선택한 엔진의 버전을 아직 알 수 없습니다. 아무것도 변경하지 않았습니다. 그 엔진으로 전환해 시작한 뒤 다시 시도하세요.",
    setupEngineUnchecked: "선택한 엔진이 실행되는지 아직 확인하지 않았습니다. 아무것도 변경하지 않았습니다. 먼저 엔진 패키지에서 확인하거나 기존 프로필을 업데이트하세요.",
  },
  ThTh: {
    setupPlanIntro: "เลือกโมเดลและโปรไฟล์เอนจิน เมื่ออัปเดตโปรไฟล์ที่มีอยู่ ขั้นถัดไปจะแสดงคำสั่งก่อนและหลังการเปลี่ยนแปลง และจะยังไม่บันทึกจนกว่าคุณจะยืนยัน",
    setupUpdateManagedNamed: "อัปเดตโปรไฟล์เอนจินที่จัดการ: {0}", setupUpdateLocalNamed: "อัปเดตโปรไฟล์เอนจิน: {0}", setupUpdateLocal: "อัปเดตโปรไฟล์เอนจิน",
    setupPlanWeight: "โมเดล", setupCommandBefore: "คำสั่งก่อนเปลี่ยน", setupCommandAfter: "คำสั่งหลังเปลี่ยน",
    setupTargetGone: "โปรไฟล์ที่เลือกถูกลบหรือถูกเปลี่ยนเป็นเอนจินที่อัปเดตที่นี่ไม่ได้ จึงไม่ได้เปลี่ยนแปลงอะไร โปรดเลือกใหม่",
    setupCommandFileMissing: "คำสั่งของเอนจินที่เลือกไม่มี -model หรือ -config ที่จะแทนที่เพียงรายการเดียว จึงไม่ได้เปลี่ยนแปลงอะไร คุณเพิ่มโปรไฟล์ที่จัดการใหม่แทนได้",
    setupCommandUnquotable: "พาธที่เลือกมีทั้งอัญประกาศเดี่ยวและอัญประกาศคู่ ซึ่งใส่ในคำสั่งไม่ได้ จึงไม่ได้เปลี่ยนแปลงอะไร โปรดเลือกไฟล์จากโฟลเดอร์อื่น",
    setupVersionUnknown: "โมเดลนี้ต้องใช้ KataGo 1.17 หรือใหม่กว่า แต่ยังไม่ทราบเวอร์ชันของเอนจินที่เลือก จึงไม่ได้เปลี่ยนแปลงอะไร โปรดสลับไปใช้เอนจินนั้นให้เริ่มทำงานก่อน แล้วลองอีกครั้ง",
    setupEngineUnchecked: "ยังไม่ได้ตรวจสอบว่าเอนจินที่เลือกเริ่มทำงานได้ จึงไม่ได้เปลี่ยนแปลงอะไร โปรดตรวจสอบในแพ็กเกจเอนจินก่อน หรืออัปเดตโปรไฟล์ที่มีอยู่แทน",
  },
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

/** Pages no setup task holds: 引擎列表 (MoreEngines, which Java opened whatever ran) and 远程算力
 *  (Java's separate center). Their own entries still show them while a task runs, and they stay
 *  usable meanwhile; the navigation stays held. */
const FREE_PAGES: Partial<Record<EngineSettingsPage, true>> = { engines: true, remote: true };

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
    // rejectOverlappingBackgroundTask). FREE_PAGES are no setup task's: their own entries (Alt+X,
    // the engine menu, the bottom toolbar, function search) still show them and they stay usable.
    const busy = setupBusy(), reason = busy ? t("AutoSetup.taskAlreadyRunning") : "";
    navButtons.forEach((b) => { b.disabled = busy; b.title = reason; });
    // A disabled fieldset preserves each card's own prerequisite/future-ticket disabled states.
    content.disabled = busy && !FREE_PAGES[active];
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
  windowInstance = {
    focus(key, nextContext) {
      frame.focus();
      if (!setupBusy() || FREE_PAGES[key]) show(key, nextContext);
      return active === key;
    },
  };
  document.body.append(frame); show(page); frame.focus();
  // A running task refuses an inspection (its refusal would open a modal message under this
  // window); the task publishes the resources as it goes.
  if (!setupBusy()) await resourceCommand({ type: "Inspect", refresh: false });
  return true;
}
