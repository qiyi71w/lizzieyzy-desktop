// Java KataGoAutoSetupDialog.createAccelerationSection + KataGoAccelerationLayout: NVIDIA only. The
// experimental backends are packages and live on the packages page.
import { state } from "../app";
import type { ResourceCommand, ResourceOutcome } from "../contract/generated";
import { confirm } from "../dialogs";
import { product, t } from "../i18n";
import { tagged, type SetupCard, type SetupContext } from "./card";
import { currentPackage, packageTarget, resourceCommand, resourceShape, resourceView, setupStatus, starts } from "./dialog";
import { action, actions, javaFormat, node, row, section, size } from "./setupText";

export function accelerationCard(ctx: SetupContext): SetupCard {
  const element = node("div", "", "setup-acceleration");
  let last = "", disposed = false;
  let pending: { task: ResourceOutcome["task"]; next: () => Promise<unknown> } | null = null;
  const complete = () => {
    const outcome = resourceView()?.lastOutcome;
    if (!pending || !outcome || outcome.task !== pending.task) return;
    const next = pending.next; pending = null;
    if (outcome.status === "done" && !disposed) queueMicrotask(() => { if (!disposed) void next(); });
  };
  const afterTask = async (op: ResourceCommand, from: string, next: () => Promise<unknown>) => {
    const result = await resourceCommand(op, from);
    if (disposed) return;
    if (result?.type === "Started") { pending = { task: result.task, next }; complete(); }
    else if (result?.type === "Verified" && (result.validation.status === "ACTIVE" || result.validation.status === "VALID")) await next();
  };
  const activate = async (asset: string, command: "EnableTensorRt" | "SwitchBackToCuda", from: string) => {
    const r = resourceView(), installed = r && currentPackage(r, asset);
    const target = installed && packageTarget(installed); if (!target || !r?.currentSetup.weight) return;
    await afterTask({ type: "Verify", target, weight: r.currentSetup.weight }, from, () => resourceCommand({ type: command }));
  };
  const render = () => {
    const r = resourceView(); if (!r) return; last = resourceShape(r); element.replaceChildren();
    const card = section(t("AutoSetup.accelerationTitle"), t("AutoSetup.accelerationSubtitle"));
    const windows = r.machine?.os === "windows", cuda = r.acceleration.find((a) => a.backend === "cuda"), trt = r.acceleration.find((a) => a.backend === "tensorrt");
    const companion = currentPackage(r, "windows-nvidia"), engine = currentPackage(r, "windows-tensorrt");
    const notApplicable = t("AutoSetup.tensorRtNotApplicable");
    if (ctx.engineId) {
      const target = state.view?.settings.engine.engines.find((p) => p.id === ctx.engineId);
      const directed = node("p", target ? javaFormat(t("AutoSetup.tensorRtDirectedTarget"), target.name) : t("AutoSetup.tensorRtTargetStale"), "setup-chip"); directed.setAttribute("aria-label", t("AutoSetup.tensorRtDirectedTargetAccessibleName")); directed.title = t("AutoSetup.tensorRtDirectedTargetAccessibleDescription"); card.append(directed);
    }
    // Each runtime: not applicable off Windows or not known yet, missing pieces, or ready.
    tagged(row(card, t("AutoSetup.nvidiaRuntime"), !windows ? t("AutoSetup.nvidiaRuntimeNotApplicable") : cuda?.missing.length ? `${t("AutoSetup.nvidiaRuntimeMissing")} ${cuda.missing.join(", ")}` : cuda ? t("AutoSetup.nvidiaRuntimeReady") : product("setupUnknown")), !windows || !cuda ? "neutral" : cuda.missing.length ? "missing" : "ready");
    const gpu = row(card, t("AutoSetup.nvidiaGpu"), r.detecting ? t("AutoSetup.gpuDetecting") : r.machine?.nvidiaGpus.length ? r.machine.nvidiaGpus.map((g) => `${g.name} · ${g.driver ?? product("setupUnknown")} · ${g.memoryMib == null ? product("setupUnknown") : size(Number(g.memoryMib) * 1024 ** 2)}${g.compute ? ` · CC ${g.compute.major}.${g.compute.minor}` : ""}`).join("\n") : t("AutoSetup.gpuDetectNotFound"));
    if (r.detecting) tagged(gpu, "neutral"); else if (!r.machine?.nvidiaGpus.length) tagged(gpu, "missing");
    gpu.setAttribute("aria-label", t("AutoSetup.tensorRtGpuAdviceAccessibleName")); gpu.title = t("AutoSetup.tensorRtGpuAdviceAccessibleDescription");
    const runtime = tagged(row(card, t("AutoSetup.tensorRtRuntimeStatus"), !windows ? notApplicable : trt?.missing.length ? `${t("AutoSetup.tensorRtRuntimeNotReady")} · ${trt.missing.join(", ")}` : trt ? t("AutoSetup.tensorRtRuntimeReady") : product("setupUnknown")), !windows || !trt ? "neutral" : trt.missing.length ? "missing" : "ready");
    runtime.setAttribute("aria-label", t("AutoSetup.tensorRtRuntimeAccessibleName")); runtime.title = t("AutoSetup.tensorRtRuntimeAccessibleDescription");
    tagged(row(card, t("AutoSetup.tensorRtCompanionStatus"), !windows ? notApplicable : companion ? t("AutoSetup.tensorRtCompanionReady") : t("AutoSetup.tensorRtCompanionMissing")), !windows ? "neutral" : companion ? "ready" : "missing");
    tagged(row(card, t("AutoSetup.tensorRtEngineStatus"), !windows ? notApplicable : engine ? t("AutoSetup.tensorRtEngineReady") : t("AutoSetup.tensorRtEngineMissing")), !windows ? "neutral" : engine ? "ready" : "missing");
    const missingActivation: string[] = [];
    if (!r.machine?.nvidiaGpus.length) missingActivation.push(t("AutoSetup.tensorRtMissingNvidiaGpu"));
    if (!trt || trt.missing.length) missingActivation.push(t("AutoSetup.tensorRtMissingRuntime"));
    if (!companion) missingActivation.push(t("AutoSetup.tensorRtMissingCompanion"));
    if (!engine) missingActivation.push(t("AutoSetup.tensorRtMissingEngine"));
    if (!r.currentSetup.weight) missingActivation.push(t("AutoSetup.tensorRtMissingWeight"));
    if (!r.inventory.gtpConfig) missingActivation.push(t("AutoSetup.tensorRtMissingGtpConfig"));
    const ready = !!windows && !missingActivation.length;
    const active = !!engine && r.currentSetup.executable === engine.executable;
    tagged(row(card, t("AutoSetup.tensorRtActivationStatus"), !windows ? notApplicable : active ? t("AutoSetup.tensorRtProfileActive") : ready ? t("AutoSetup.tensorRtProfileInactive") : `${t("AutoSetup.tensorRtProfileNotReady")} · ${missingActivation.join(", ")}`), !windows || ready && !active ? "neutral" : active ? "ready" : "missing");
    const repair = starts(action("setup.acceleration.repair", t("AutoSetup.repairTensorRt"), async () => {
      if (await confirm(t("AutoSetup.tensorRtRepairConfirmTitle"), javaFormat(t("AutoSetup.tensorRtRepairConfirmMessage"), "3.7 GB", t("AutoSetup.tensorRtGpuHint")))) await resourceCommand({ type: "RepairTensorRt", confirmed: true }, "setup.acceleration.repair");
    }, !!windows)); repair.title = t("AutoSetup.repairTensorRtTooltip"); repair.setAttribute("aria-label", t("AutoSetup.repairTensorRtAccessibleName")); repair.setAttribute("aria-description", t("AutoSetup.repairTensorRtAccessibleDescription"));
    const enable = starts(action("setup.acceleration.enable", t("AutoSetup.enableTensorRt"), () => activate("windows-tensorrt", "EnableTensorRt", "setup.acceleration.enable"), ready && !active)); enable.title = t("AutoSetup.enableTensorRtTooltip"); enable.setAttribute("aria-label", t("AutoSetup.enableTensorRtAccessibleName")); enable.setAttribute("aria-description", t("AutoSetup.enableTensorRtAccessibleDescription"));
    // TensorRT's next step on Windows: switch to it once every piece is here, else install them.
    if (windows && !active) (ready ? enable : repair).classList.add("primary");
    card.append(node("h4", t("AutoSetup.installTensorRt")), node("p", t("AutoSetup.accelerationTensorRtHint"), "setup-hint")); actions(card, repair, enable);
    card.append(node("p", product("pkgRepairHint"), "setup-hint"));
    card.append(node("h4", t("AutoSetup.maintenanceActions")));
    actions(card,
      starts(action("setup.acceleration.checkNvidia", product("pkgCheckNvidia"), async () => { if (await confirm(product("pkgCheckNvidia"), product("setupNvidiaConfirm"))) await resourceCommand({ type: "Download", item: { type: "NvidiaRuntime", backend: "cuda", confirmed: true } }, "setup.acceleration.checkNvidia"); }, !!windows && !!cuda?.missing.length)),
      starts(action("setup.acceleration.cuda", t("AutoSetup.switchBackCuda"), () => activate("windows-nvidia", "SwitchBackToCuda", "setup.acceleration.cuda"), !!windows && !!companion && !!r.currentSetup.weight && !!r.inventory.gtpConfig && r.currentSetup.executable !== companion.executable)),
      starts(action("setup.acceleration.cleanCache", t("AutoSetup.cleanTensorRtCache"), async () => {
        const result = await resourceCommand({ type: "CleanNvidiaCache", confirmed: false }); if (result?.type !== "CacheSize") return;
        if (!Number(result.bytes)) { setupStatus(t("AutoSetup.cleanTensorRtCacheEmpty")); return; }
        if (await confirm(t("AutoSetup.cleanTensorRtCache"), javaFormat(t("AutoSetup.cleanTensorRtCacheConfirm"), size(result.bytes)))) await resourceCommand({ type: "CleanNvidiaCache", confirmed: true }, "setup.acceleration.cleanCache");
      }, !!windows && Number(trt?.cacheBytes ?? 0) > 0)));
    card.append(node("p", product("pkgCheckNvidiaHint"), "setup-hint"));
    element.append(card);
  };
  return { element, update() { complete(); const r = resourceView(); if (r && resourceShape(r) !== last) render(); }, dispose() { disposed = true; pending = null; } };
}
