// Java KataGoAutoSetupDialog.createAccelerationSection + KataGoAccelerationLayout: NVIDIA only. The
// experimental backends are packages and live on the packages page.
import { confirm } from "../dialogs";
import { product, t } from "../i18n";
import { tagged, type SetupCard, type SetupContext } from "./card";
import { currentPackage, hasSetupWeight, openEngineSettings, packageSetup, resourceCommand, resourceShape, resourceView, setupStatus, starts } from "./dialog";
import { action, actions, javaFormat, node, row, section, size } from "./setupText";

export function accelerationCard(ctx: SetupContext): SetupCard {
  const element = node("div", "", "setup-acceleration");
  let last = "";
  const setup = packageSetup("acceleration");
  const activate = (asset: string, from: string) => {
    const r = resourceView(), installed = r && currentPackage(r, asset);
    if (installed && r) return setup.use(installed, from, ctx.engineId ?? r.currentSetup.profileId ?? r.setupTargets[0]?.profileId);
  };
  const render = () => {
    const r = resourceView(); if (!r) return; last = resourceShape(r); element.replaceChildren();
    const windows = r.machine?.os === "windows", cuda = r.acceleration.find((a) => a.backend === "cuda"), trt = r.acceleration.find((a) => a.backend === "tensorrt");
    const companion = currentPackage(r, "windows-nvidia"), engine = currentPackage(r, "windows-tensorrt");
    const card = section(t("AutoSetup.accelerationTitle"), !r.machine ? "" : product(windows ? "pkgAccelSetup" : "pkgAccelWindowsOnly"));
    if (ctx.engineId) {
      const target = r.setupTargets.find((p) => p.profileId === ctx.engineId);
      const directed = node("p", target ? javaFormat(t("AutoSetup.tensorRtDirectedTarget"), target.name) : t("AutoSetup.tensorRtTargetStale"), "setup-chip"); directed.setAttribute("aria-label", t("AutoSetup.tensorRtDirectedTargetAccessibleName")); directed.title = t("AutoSetup.tensorRtDirectedTargetAccessibleDescription"); card.append(directed);
    }
    const gpu = row(card, t("AutoSetup.nvidiaGpu"), r.detecting ? t("AutoSetup.gpuDetecting") : r.machine?.nvidiaGpus.length ? r.machine.nvidiaGpus.map((g) => `${g.name} · ${g.driver ?? product("setupUnknown")} · ${g.memoryMib == null ? product("setupUnknown") : size(Number(g.memoryMib) * 1024 ** 2)}${g.compute ? ` · CC ${g.compute.major}.${g.compute.minor}` : ""}`).join("\n") : t("AutoSetup.gpuDetectNotFound"));
    if (r.detecting) tagged(gpu, "neutral"); else if (!r.machine?.nvidiaGpus.length) tagged(gpu, "missing");
    gpu.setAttribute("aria-label", t("AutoSetup.tensorRtGpuAdviceAccessibleName")); gpu.title = t("AutoSetup.tensorRtGpuAdviceAccessibleDescription");
    if (!windows) {
      if (r.machine) actions(card, action("setup.acceleration.packages", product("pkgViewInPage"), () => openEngineSettings("packages")));
      element.append(card);
      return;
    }
    tagged(row(card, t("AutoSetup.nvidiaRuntime"), cuda?.missing.length ? product("pkgNvidiaRuntimeMissing", cuda.missing.join(", ")) : cuda ? t("AutoSetup.nvidiaRuntimeReady") : product("setupUnknown")), !cuda ? "neutral" : cuda.missing.length ? "missing" : "ready");
    const runtime = tagged(row(card, t("AutoSetup.tensorRtRuntimeStatus"), trt?.missing.length ? `${t("AutoSetup.tensorRtRuntimeNotReady")} · ${trt.missing.join(", ")}` : trt ? t("AutoSetup.tensorRtRuntimeReady") : product("setupUnknown")), !trt ? "neutral" : trt.missing.length ? "missing" : "ready");
    runtime.setAttribute("aria-label", t("AutoSetup.tensorRtRuntimeAccessibleName")); runtime.title = t("AutoSetup.tensorRtRuntimeAccessibleDescription");
    tagged(row(card, t("AutoSetup.tensorRtCompanionStatus"), companion ? t("AutoSetup.tensorRtCompanionReady") : t("AutoSetup.tensorRtCompanionMissing")), companion ? "ready" : "missing");
    tagged(row(card, t("AutoSetup.tensorRtEngineStatus"), engine ? t("AutoSetup.tensorRtEngineReady") : t("AutoSetup.tensorRtEngineMissing")), engine ? "ready" : "missing");
    const missingActivation: string[] = [];
    if (!r.machine?.nvidiaGpus.length) missingActivation.push(t("AutoSetup.tensorRtMissingNvidiaGpu"));
    if (!trt || trt.missing.length) missingActivation.push(t("AutoSetup.tensorRtMissingRuntime"));
    if (!engine) missingActivation.push(t("AutoSetup.tensorRtMissingEngine"));
    if (engine && !hasSetupWeight(r, engine.executable)) missingActivation.push(t("AutoSetup.tensorRtMissingWeight"));
    if (!r.inventory.gtpConfig) missingActivation.push(t("AutoSetup.tensorRtMissingGtpConfig"));
    const ready = !missingActivation.length;
    const active = !!engine && !!r.engineStatus?.running && r.currentSetup.discoverySource === "foreground" && r.currentSetup.executable === engine.executable;
    tagged(row(card, t("AutoSetup.tensorRtActivationStatus"), active ? t("AutoSetup.tensorRtProfileActive") : ready ? t("AutoSetup.tensorRtProfileInactive") : `${t("AutoSetup.tensorRtProfileNotReady")} · ${missingActivation.join(", ")}`), ready && !active ? "neutral" : active ? "ready" : "missing");
    const repair = starts(action("setup.acceleration.repair", t("AutoSetup.repairTensorRt"), async () => {
      if (await confirm(t("AutoSetup.tensorRtRepairConfirmTitle"), javaFormat(t("AutoSetup.tensorRtRepairConfirmMessage"), "3.7 GB", t("AutoSetup.tensorRtGpuHint")))) await resourceCommand({ type: "RepairTensorRt", confirmed: true }, "setup.acceleration.repair");
    })); repair.title = t("AutoSetup.repairTensorRtTooltip"); repair.setAttribute("aria-label", t("AutoSetup.repairTensorRtAccessibleName")); repair.setAttribute("aria-description", t("AutoSetup.repairTensorRtAccessibleDescription"));
    const enable = starts(action("setup.acceleration.enable", t("AutoSetup.enableTensorRt"), () => activate("windows-tensorrt", "setup.acceleration.enable"), ready)); enable.title = t("AutoSetup.enableTensorRtTooltip"); enable.setAttribute("aria-label", t("AutoSetup.enableTensorRtAccessibleName")); enable.setAttribute("aria-description", t("AutoSetup.enableTensorRtAccessibleDescription"));
    // TensorRT's next step on Windows: switch to it once every piece is here, else install them.
    if (!active) (ready ? enable : repair).classList.add("primary");
    card.append(node("h4", t("AutoSetup.installTensorRt")), node("p", t("AutoSetup.tensorRtGpuHint"), "setup-hint")); actions(card, repair, enable);
    card.append(node("p", product("pkgRepairHint"), "setup-hint"));
    card.append(node("h4", t("AutoSetup.maintenanceActions")));
    actions(card,
      starts(action("setup.acceleration.checkNvidia", product("pkgCheckNvidia"), async () => { if (await confirm(product("pkgCheckNvidia"), product("setupNvidiaConfirm"))) await resourceCommand({ type: "Download", item: { type: "NvidiaRuntime", backend: "cuda", confirmed: true } }, "setup.acceleration.checkNvidia"); }, !!cuda?.missing.length)),
      starts(action("setup.acceleration.cuda", t("AutoSetup.switchBackCuda"), () => activate("windows-nvidia", "setup.acceleration.cuda"), !!companion && hasSetupWeight(r, companion.executable) && !!r.inventory.gtpConfig)),
      starts(action("setup.acceleration.cleanCache", t("AutoSetup.cleanTensorRtCache"), async () => {
        const result = await resourceCommand({ type: "CleanNvidiaCache", confirmed: false }); if (result?.type !== "CacheSize") return;
        if (!Number(result.bytes)) { setupStatus(t("AutoSetup.cleanTensorRtCacheEmpty")); return; }
        if (await confirm(t("AutoSetup.cleanTensorRtCache"), javaFormat(t("AutoSetup.cleanTensorRtCacheConfirm"), size(result.bytes)))) await resourceCommand({ type: "CleanNvidiaCache", confirmed: true }, "setup.acceleration.cleanCache");
      }, Number(trt?.cacheBytes ?? 0) > 0)));
    element.append(card);
  };
  return { element, update() { setup.complete(); const r = resourceView(); if (r && resourceShape(r) !== last) render(); }, dispose: setup.dispose };
}
