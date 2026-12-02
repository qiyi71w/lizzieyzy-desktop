// Java KataGoAutoSetupDialog.createOverviewSection, with the approved separate-delivery inventory:
// the current setup, this computer and the recommended package, whose row is on the packages page.
import { invoke } from "@tauri-apps/api/core";
import { message } from "../dialogs";
import { diagnosisText } from "../engine/diagnosis";
import { errorText } from "../errorText";
import { product, t } from "../i18n";
import { tagged, type SetupCard, type SetupContext } from "./card";
import { currentPackage, openEngineSettings, planSetup, resourceCommand, resourceShape, resourceView, setupHealthy, setupStatus, setupVerified, starts, taskPlace } from "./dialog";
import { dependencyRows, packageLine, packageTitle, reasonText, recheckButton, validationText } from "./packages";
import { action, actions, node, notice, row, section, size } from "./setupText";

export function overviewCard(_ctx: SetupContext): SetupCard {
  const element = node("div", "", "setup-overview");
  let last = "", detailsOpen = false;
  return { element, update(view) {
    const r = resourceView(), foreground = view.engine.foreground;
    const engineState = `${foreground?.index}:${foreground?.ready}:${foreground?.version}`;
    const shape = r ? `${engineState}\n${resourceShape(r)}` : "";
    if (!r || shape === last) return; last = shape;
    element.replaceChildren(notice());
    const summary = section(t("AutoSetup.overviewTitle"), t("AutoSetup.overviewSubtitle"), recheckButton("setup.refresh")), s = r.currentSetup;
    const model = row(summary, t("AutoSetup.localWeightModel"), s.modelName ?? t("AutoSetup.notFound"));
    if (!s.modelName) tagged(model, "missing");
    const activePackage = r.inventory.packages.find((p) => p.executable === s.executable);
    const activeAsset = r.packages.find((a) => a.id === activePackage?.receipt.assetId);
    const packageNames: Record<string, string> = { cuda: t("AutoSetup.packageNvidia"), tensorrt: t("AutoSetup.packageTensorRt"), opencl: t("AutoSetup.packageOpenCl"), eigen: t("AutoSetup.packageCpu") };
    row(summary, t("AutoSetup.packageType"), activeAsset ? packageNames[activeAsset.backend] ?? t("AutoSetup.packageWithKataGo") : s.executable ? t("AutoSetup.packageExternal") : t("AutoSetup.packageWithoutEngine"));
    const checkedExecutable = s.executable ?? r.chosenEngine?.executable;
    const checked = r.verificationExecutable === checkedExecutable ? r.verification : null;
    const running = !!foreground?.ready && s.discoverySource === "foreground";
    const validation = row(summary, t("AutoSetup.engineValidation"), running ? t("AutoSetup.validationRunning") : checked ? validationText(checked.status) : t("AutoSetup.validationNotAvailable"));
    if (checked) validation.title = checked.diagnosis ? diagnosisText(checked.diagnosis) : checked.detail;
    // The setup works: no step on this page is the next thing to do.
    const healthy = setupHealthy();
    tagged(validation, healthy ? "ready" : checked ? "failed" : "neutral");
    let next: HTMLButtonElement | null = null;
    const details = node("div", "", "setup-technical"); details.hidden = !detailsOpen;
    const sourceNames: Record<string, string> = { foreground: t("AutoSetup.sourceCurrentEngine"), default: t("AutoSetup.sourceDefaultEngine"), local: t("AutoSetup.sourceManualSelection"), downloaded: t("AutoSetup.sourceRememberedSetup"), imported: t("AutoSetup.sourceManualSelection") };
    const paths = [[t("AutoSetup.localEngine"), s.executable], [t("AutoSetup.localWeight"), s.weight], [t("AutoSetup.gtpConfig"), s.config], [t("AutoSetup.analysisConfig"), s.analysisConfig], [t("AutoSetup.discoverySource"), sourceNames[s.discoverySource] ?? t("AutoSetup.sourceNone")]];
    for (const [label, value] of paths) row(details, label ?? "", value ?? t("AutoSetup.notFound"));
    const disclose = action("setup.technical", t("AutoSetup.technicalDetails"), () => { detailsOpen = !detailsOpen; details.hidden = !detailsOpen; disclose.setAttribute("aria-expanded", String(detailsOpen)); }); disclose.setAttribute("aria-expanded", String(detailsOpen));
    actions(summary, disclose, action("setup.copyPaths", t("AutoSetup.copyPaths"), async () => {
      try { await navigator.clipboard.writeText(paths.map(([label, value]) => `${label}: ${value ?? ""}`).join("\n")); setupStatus(product("setupCopied")); }
      catch { setupStatus(product("setupCopyFailed")); }
    }));
    summary.append(details);
    // 选择已有 KataGo is also where 初始化设置's choice of a local KataGo stops.
    const chooseLocal = taskPlace(starts(action("setup.chooseLocal", t("AutoSetup.chooseExistingKataGo"), () => resourceCommand({ type: "ChooseLocalEngine", choice: { executable: null, config: null, weight: null } }, "setup.chooseLocal"))), "choose", "local");
    actions(summary,
      chooseLocal,
      starts(action("setup.repairAnalysis", t("AutoSetup.repairAnalysisConfig"), () => resourceCommand({ type: "RepairAnalysisConfig" }, "setup.repairAnalysis"), !!r.inventory.gtpConfig)),
      action("setup.openFolder", t("AutoSetup.openAppFolder"), () => resourceCommand({ type: "OpenResourceFolder" })),
      action("setup.fullDownloads", t("AutoSetup.viewFullDownloads"), async () => { try { await invoke("open_katago_releases"); } catch (error) { await message(t("AutoSetup.title"), errorText(error), "error"); } }));
    if (r.chosenEngine) {
      const chosen = section(t("AutoSetup.sourceManualSelection"));
      row(chosen, t("AutoSetup.localEngine"), r.chosenEngine.executable); row(chosen, t("AutoSetup.localWeight"), r.chosenWeight ?? t("AutoSetup.notFound"));
      const useLocal = starts(action("setup.useLocal", product("setupUse"), () => planSetup(r.chosenEngine!, "Engine", r.chosenWeight ?? undefined), setupVerified(r.chosenEngine)));
      if (!healthy && !useLocal.disabled) next = useLocal;
      actions(chosen, useLocal); summary.append(chosen);
    }
    element.append(summary);
    // The detection run when the window opens (or started elsewhere) stops at this section's title.
    const machinePlace = taskPlace(node("span", "", "setup-task-place"), "inspect", "machine");
    const machine = section(product("setupComputer"), product("setupSeparate"), machinePlace), m = r.machine;
    row(machine, product("setupOsArch"), m ? `${m.os} / ${m.arch}${m.rosetta ? " (Rosetta)" : ""}` : product("setupUnknown"));
    row(machine, product("setupCpu"), m ? `${m.cpuName ?? product("setupUnknown")}${m.logicalCpus ? ` · ${m.logicalCpus}` : ""}` : product("setupUnknown"));
    row(machine, product("setupMemory"), size(m?.totalMemoryBytes));
    row(machine, product("setupGpu"), m?.nvidiaGpus.length ? m.nvidiaGpus.map((g) => `${g.name} · ${product("setupVram")}: ${g.memoryMib == null ? product("setupUnknown") : size(Number(g.memoryMib) * 1024 ** 2)} · ${product("setupDriver")}: ${g.driver ?? product("setupUnknown")}`).join("\n") : m?.gpuNames.length ? m.gpuNames.join("\n") : m?.apple?.chip ? `${m.apple.chip} · Metal · ${product("setupVram")}: ${product("setupUnknown")}` : product("setupUnknown"));
    element.append(machine);
    // The recommended package: its hardware, why, its state, and the way to its row.
    const recommended = r.recommendation?.packages.find((p) => p.recommended);
    const asset = recommended && r.packages.find((a) => a.id === recommended.assetId);
    const recommendation = section(product("setupRecommended"));
    if (recommended && asset) {
      const installed = currentPackage(r, asset.id), inUse = !!installed && s.executable === installed.executable;
      const view = starts(action("setup.recommended.view", product("pkgViewInPage"), () => openEngineSettings("packages", { packageId: asset.id })));
      const controls: HTMLElement[] = installed ? [tagged(node("span", product(inUse ? "pkgInUse" : "setupInstalled")), "ready"), view] : [view];
      const item = node("article", "", "setup-package");
      item.append(packageLine(packageTitle(asset, r.packages), recommended.reasons.map(reasonText).join(" · "), ...controls));
      recommendation.append(item);
      dependencyRows(recommendation, recommended);
      if (!healthy && !next && !inUse) next = view;
    } else {
      recommendation.append(node("p", r.recommendation?.packages.length ? product("setupNoEligible") : product("setupUnknown")));
      if (r.recommendation?.packages.length) actions(recommendation, starts(action("setup.recommended.view", product("pkgViewInPage"), () => openEngineSettings("packages"))));
    }
    element.append(recommendation);
    // No recommendation to follow: pointing at an existing KataGo is the way forward.
    (next ?? (healthy ? null : chooseLocal))?.classList.add("primary");
  } };
}
