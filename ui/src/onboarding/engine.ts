// 引擎: with engines (imported, or the guide opened again) the default engine and the others with
// whether they start, and the way to 引擎设置; without any, this computer and four ways to get one:
// the recommended package and weight downloaded in the background (download.ts), an existing KataGo
// (引擎设置's 选择已有 KataGo, then its 确认引擎配置), a downloaded package (引擎包's 导入引擎包…, then
// 使用此配置…) or nothing for now.
import { state } from "../app";
import type { EngineProfile, InstalledPackage, WorkbenchView } from "../contract/generated";
import { groupTitle, row } from "../engine/controls";
import { product } from "../i18n";
import { tagged } from "../setup/card";
import { packageTarget, planSetup, resourceCommand, resourceView, setupBusy, setupVerified } from "../setup/dialog";
import { importPackage, validationText } from "../setup/packages";
import { size } from "../setup/setupText";
import { downloadState, recommendedDownload, startRecommendedDownload } from "./download";
import { choiceList, el, pageHead, type GuideContext, type Step } from "./step";

type Way = "download" | "local" | "package" | "later";

/** 打开「引擎设置」 as a link inside a note. */
function settingsLink(ctx: GuideContext, page: "overview" | "engines"): HTMLButtonElement {
  const link = el("button", "ds-link", product("obOpenEngineSettings", product("engineSettingsTitle")));
  link.type = "button";
  link.dataset.key = "guide.engine.settings";
  link.onclick = () => void ctx.openEngineSettings(page);
  return link;
}

/** Where to set the engine up later, as the menus name it. */
export function engineSettingsPath(): string {
  return `${product("obEngineMenu")} > ${product("engineSettingsTitle")}`;
}

/** The engines there are: the default one with whether it starts, then the others. */
function engineList(host: HTMLElement, ctx: GuideContext, engines: EngineProfile[], view: WorkbenchView): void {
  const imported = () => ctx.imported() ? [tagged(el("span", "", product("obImported")), "neutral")] : [];
  const status = (index: number): HTMLElement[] => {
    const entry = view.engine.engines[index];
    const foreground = view.engine.foreground?.index === index;
    if (foreground && view.engine.foreground?.ready) return [tagged(el("span", "", product("obEngineReady")), "ready")];
    if (foreground && view.engine.down) return [tagged(el("span", "", product("obEngineFailed")), "failed")];
    if (entry?.state === "Loading") return [tagged(el("span", "", product("obEngineStarting")), "neutral")];
    if (entry?.state === "Ready") return [tagged(el("span", "", product("obEngineReady")), "ready")];
    return [];
  };
  const line = (profile: EngineProfile) => {
    const k = engines.indexOf(profile);
    const tags = el("span", "ob-tags");
    tags.append(...imported(), ...status(k));
    row(host, profile.name, profile.command, tags).classList.add("ob-engine");
  };
  const fallback = engines.find((e) => e.isDefault);
  groupTitle(host, product("obEngineDefault"));
  if (fallback) line(fallback);
  else row(host, product("obEngineNoDefault"), "");
  const others = engines.filter((e) => e !== fallback);
  if (others.length) {
    groupTitle(host, product("obEngineOthers"));
    for (const profile of others) line(profile);
  }
  const note = el("p", "ds-note", product("obEngineMore"));
  note.append(" ", settingsLink(ctx, "engines"));
  host.append(note);
}

/** This computer: its system and its graphics. */
function machineRows(host: HTMLElement): void {
  const m = resourceView()?.machine;
  groupTitle(host, product("obComputer"));
  row(host, product("obSystem"), "", m ? `${m.os} · ${m.arch}${m.rosetta ? " (Rosetta)" : ""}` : product("setupUnknown"));
  const gpu = m?.nvidiaGpus.length
    ? m.nvidiaGpus.map((g) => `${g.name}${g.memoryMib == null ? "" : ` · ${product("setupVram")} ${size(Number(g.memoryMib) * 1024 ** 2)}`}`).join("\n")
    : m?.apple?.chip ?? product("setupUnknown");
  row(host, product("setupGpu"), "", gpu);
}

export function engineStep(ctx: GuideContext): Step {
  const element = el("section", "ob-page");
  let way: Way | null = null;
  /** The local choice's or the package import's task, until its outcome. */
  let pending: { way: Way; task: number } | null = null;
  /** The package the import installed, once it has. */
  let importedPackage: InstalledPackage | null = null;
  let packagesBefore = new Set<string>();
  let drawn = "";
  /** The page lists the engines there are (no choices). */
  let listing = false;

  const draw = (view: WorkbenchView) => {
    const engines = view.settings.engine.engines;
    const r = resourceView();
    const offer = recommendedDownload();
    const chain = downloadState();
    const shape = JSON.stringify([engines.map((e) => [e.name, e.isDefault, e.command]), view.engine.engines.map((e) => e.state), view.engine.foreground?.ready, !!view.engine.down,
      "reason" in offer ? offer.reason : [offer.asset.id, offer.model.id, offer.size], chain?.phase, chain?.reason, r?.chosenEngine, r?.verification?.status, r?.verificationExecutable, pending?.task, importedPackage?.executable, setupBusy(), ctx.imported()]);
    if (shape === drawn) return;
    drawn = shape;
    element.replaceChildren();
    // Engines set up before the guide's choice took effect are listed; a chain started here keeps
    // its choices on the page until it is done.
    listing = engines.length > 0 && (!chain || chain.phase === "done") && !pending && !importedPackage && way === null;
    if (listing) {
      pageHead(element, product("obEngineTitle"), product(ctx.imported() ? "obEngineImported" : "obEngineCount", engines.length));
      engineList(element, ctx, engines, view);
      return;
    }
    pageHead(element, product("obEngineTitle"), product("obEngineLead"));
    machineRows(element);
    groupTitle(element, product("obHow"));
    const chooseProgram = el("button", "", product("obChooseProgram"));
    chooseProgram.type = "button";
    chooseProgram.dataset.key = "guide.engine.chooseProgram";
    chooseProgram.disabled = setupBusy();
    chooseProgram.onclick = async () => {
      select("local");
      const result = await resourceCommand({ type: "ChooseLocalEngine", choice: { executable: null, config: null, weight: null } });
      if (result?.type === "Started") pending = { way: "local", task: result.task };
      redraw();
    };
    const chooseFile = el("button", "", product("obChooseFile"));
    chooseFile.type = "button";
    chooseFile.dataset.key = "guide.engine.chooseFile";
    chooseFile.disabled = setupBusy() || !r;
    chooseFile.onclick = async () => {
      if (!r) return;
      select("package");
      packagesBefore = new Set(r.inventory.packages.map((p) => `${p.executable}:${p.receipt.archiveSha256}`));
      importedPackage = null;
      const result = await importPackage(r);
      if (result?.type === "Started") pending = { way: "package", task: result.task };
      redraw();
    };
    const choices = choiceList(element, product("obHow"), "engine", [
      { key: "download", title: product("obDownload"), sub: "" },
      { key: "local", title: product("obLocal"), sub: product("obLocalSub"), controls: [chooseProgram] },
      { key: "package", title: product("obPackage"), sub: product("obPackageSub"), controls: [chooseFile] },
      { key: "later", title: product("obLater"), sub: product("obLaterSub", engineSettingsPath()) },
    ]);
    const [download, local, pack] = choices;
    // The download's line: what it fetches and its size, how far it is, or why it cannot.
    if (chain && chain.phase !== "failed") download.sub.textContent = chain.phase === "done" ? product("obDownloadDone") : product("obDownloadRunning", chain.packageName, chain.modelName);
    else if ("reason" in offer) { download.sub.textContent = offer.reason; download.radio.disabled = true; }
    else download.sub.textContent = product("obDownloadSub", offer.packageName, offer.modelName, offer.size);
    if (chain?.phase === "failed") download.sub.textContent = `${product("obDownloadFailed", chain.reason)}\n${download.sub.textContent}`;
    // The existing KataGo chosen and its check.
    if (r?.chosenEngine) {
      const checked = r.verificationExecutable === r.chosenEngine.executable ? r.verification : null;
      local.sub.textContent = `${r.chosenEngine.executable}\n${r.chosenWeight ?? ""}\n${pending?.way === "local" ? product("obChecking") : checked ? validationText(checked.status) : ""}`.replace(/\n+$/, "");
    } else if (pending?.way === "local") local.sub.textContent = product("obChecking");
    if (pending?.way === "package") pack.sub.textContent = product("obChecking");
    else if (importedPackage) {
      const checked = r?.verifications[importedPackage.executable];
      pack.sub.textContent = `${importedPackage.directory}\n${checked ? validationText(checked.status) : ""}`.trim();
    }
    if (way === null) way = chain && chain.phase !== "failed" ? "download" : download.radio.disabled ? "local" : "download";
    for (const choice of choices) {
      choice.radio.checked = choice.radio.value === way;
      choice.radio.addEventListener("change", () => { if (choice.radio.checked) select(choice.radio.value as Way); });
    }
    const note = el("p", "ds-note", product("obEngineNote"));
    note.append(" ", settingsLink(ctx, "overview"));
    element.append(note);
  };
  const redraw = () => {
    drawn = "";
    if (state.view) draw(state.view);
    ctx.refresh();
  };
  const select = (next: Way) => {
    way = next;
    ctx.refresh();
  };
  if (state.view) draw(state.view);

  return {
    element,
    update(view) {
      const outcome = resourceView()?.lastOutcome;
      if (pending && outcome?.task === pending.task) {
        if (pending.way === "package" && outcome.status === "done") {
          const r = resourceView();
          importedPackage = r?.inventory.packages.find((p) => !packagesBefore.has(`${p.executable}:${p.receipt.archiveSha256}`)) ?? null;
        }
        pending = null;
      }
      draw(view);
      ctx.refresh();
    },
    shown: () => { if (state.view) draw(state.view); },
    primary() {
      const chain = downloadState();
      if (listing || way === "later" || way === null) return { label: product("obNext"), enabled: true };
      if (way === "download") return { label: chain && chain.phase !== "failed" ? product("obNext") : product("obDownloadContinue"), enabled: true };
      const r = resourceView();
      if (way === "local") return { label: product("obNext"), enabled: !pending && !!r?.chosenEngine && setupVerified(r.chosenEngine) };
      const target = importedPackage && packageTarget(importedPackage);
      return { label: product("obNext"), enabled: !pending && !!target && setupVerified(target) };
    },
    async commit() {
      const r = resourceView();
      if (listing || way === "later" || way === null) return true;
      if (way === "download") {
        const chain = downloadState();
        if (chain && chain.phase !== "failed") return true;
        const offer = recommendedDownload();
        if ("reason" in offer) return false;
        startRecommendedDownload(offer.asset, offer.model, offer.packageName, offer.modelName);
        return true;
      }
      if (way === "local" && r?.chosenEngine) {
        await planSetup(r.chosenEngine, "Engine", r.chosenWeight ?? undefined);
        return true;
      }
      const target = importedPackage && packageTarget(importedPackage);
      if (way === "package" && target) {
        await planSetup(target, "Engine");
        return true;
      }
      return false;
    },
  };
}
