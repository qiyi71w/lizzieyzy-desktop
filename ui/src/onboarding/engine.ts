// 引擎: with engines (imported, or the guide opened again) the default engine and the others with
// whether they start, the choice to add a package of the folder that none of them runs, and the way
// to 引擎设置; without any, this computer and four ways to get one:
// the recommended package and weight downloaded in the background (download.ts), an existing KataGo
// (引擎设置's 选择已有 KataGo, then its 确认引擎配置), a downloaded package (引擎包's 导入引擎包…, then
// 使用此配置…) or nothing for now.
import { state } from "../app";
import type { InstalledPackage, WorkbenchView } from "../contract/generated";
import { groupTitle, row } from "../engine/controls";
import { product } from "../i18n";
import { tagged } from "../setup/card";
import { canChooseSetup, goWeights, guideCommand, packageTarget, planSetup, resourceCommand, resourceView, setupBusy } from "../setup/dialog";
import { backendLabel, importPackage, packageTitle, validationText } from "../setup/packages";
import { size } from "../setup/setupText";
import { downloadState, recommendedDownload, runningText, startRecommendedDownload } from "./download";
import { folderBlock, folderHeld } from "./place";
import { choiceList, el, importedTag, pageHead, type GuideContext, type Step } from "./step";

type Way = "download" | "installed" | "local" | "package" | "later" | "keep";

/** An installed package as 引擎包 names it. */
function installedName(p: InstalledPackage): string {
  const packages = resourceView()?.packages ?? [], backend = p.receipt.experimentalBackend;
  const asset = packages.find((a) => a.id === p.receipt.assetId);
  return backend ? backendLabel(backend) : asset ? packageTitle(asset, packages) : p.receipt.assetId;
}

/** 打开「引擎设置」 as a link inside a note; `closed` runs once the window is closed again. */
function settingsLink(ctx: GuideContext, page: "overview" | "engines", closed: () => void): HTMLButtonElement {
  const link = el("button", "ds-link", product("obOpenEngineSettings", product("engineSettingsTitle")));
  link.type = "button";
  link.dataset.key = "guide.engine.settings";
  link.onclick = async () => {
    await ctx.openEngineSettings(page);
    closed();
  };
  return link;
}

/** Where to set the engine up later, as the menus name it. */
export function engineSettingsPath(): string {
  return `${product("obEngineMenu")} > ${product("engineSettingsTitle")}`;
}

/** Whether engine `index` starts, as far as this session knows: ready, starting, failed (the
 *  foreground seat's last failure), or not checked (never started here; remote engines are not
 *  started just to find out). */
function engineStatus(view: WorkbenchView, index: number): HTMLElement {
  const tag = (key: string, tone: "ready" | "failed" | "neutral") => tagged(el("span", "", product(key)), tone);
  const fg = view.engine.foreground;
  if (fg?.index === index) return fg.ready ? tag("obEngineReady", "ready") : tag("obEngineStarting", "neutral");
  if (view.engine.down?.index === index) return tag("obEngineFailed", "failed");
  const entry = view.engine.engines[index]?.state;
  if (entry === "Ready") return tag("obEngineReady", "ready");
  if (entry === "Loading") return tag("obEngineStarting", "neutral");
  return tag("obEngineUnchecked", "neutral");
}

/** The engines there are: the default one with whether it starts, then the others. Commands are
 *  shown as the core masks them (`EngineEntryView.command`), never with their credentials. */
function engineList(host: HTMLElement, ctx: GuideContext, view: WorkbenchView, closed: () => void): void {
  const engines = view.settings.engine.engines;
  const imported = view.java_import.guide && new Set(view.java_import.guide.engine_ids);
  const allImported = imported && engines.every(e => imported.has(e.id));
  pageHead(host, product("obEngineTitle"), product(allImported ? "obEngineImported" : "obEngineCount", engines.length));
  const line = (k: number) => {
    const tags = el("span", "ob-tags");
    if (imported?.has(engines[k].id)) tags.append(importedTag());
    tags.append(engineStatus(view, k));
    row(host, engines[k].name, view.engine.engines[k]?.command ?? "", tags).classList.add("ob-engine");
  };
  const first = view.settings.engine.default_index;
  if (first !== null) {
    groupTitle(host, product("obEngineDefault"));
    line(first);
  }
  if (first === null || engines.length > 1) {
    groupTitle(host, product("obEngineOthers"));
    engines.forEach((_, k) => { if (k !== first) line(k); });
  }
  const note = el("p", "ds-note", product("obEngineMore"));
  note.append(" ", settingsLink(ctx, "engines", closed));
  host.append(note);
}

/** This computer: its system and its graphics. */
function machineRows(host: HTMLElement): void {
  const m = resourceView()?.machine;
  groupTitle(host, product("obComputer"));
  row(host, product("obSystem"), "", m ? `${m.os} · ${m.arch}${m.rosetta ? " (Rosetta)" : ""}` : product("setupUnknown"));
  const gpu = m?.nvidiaGpus.length
    ? m.nvidiaGpus.map((g) => `${g.name}${g.memoryMib == null ? "" : ` · ${product("setupVram")} ${size(Number(g.memoryMib) * 1024 ** 2)}`}`).join("\n")
    : m?.gpuNames.length ? m.gpuNames.join("\n") : m?.apple?.chip ?? product("setupUnknown");
  row(host, product("setupGpu"), "", el("span", "ds-row-unit ob-gpu", gpu));
}

export function engineStep(ctx: GuideContext): Step {
  const element = el("section", "ob-page");
  /** The way the user chose on this page; until then the page proposes one (`way`). */
  let chosen: Way | null = null;
  /** The local choice's or the package import's task, until its outcome. */
  let pending: { way: Way; task: number } | null = null;
  /** The package the import installed, once it has. */
  let importedPackage: InstalledPackage | null = null;
  const place = folderBlock(ctx);
  let folder = state.view?.folder.path;
  /** The program of the package chosen among those in the folder. */
  let installedProgram = "";
  /** The main button sets that package up. */
  let applying = false;
  /** The page lists the engines there are, and by default keeps them as they are. */
  let listing = false;
  /** There, the user chose to add the folder's package to them. */
  let adding = false;
  /** The packages in the folder that can run, those with a weight there first; beside engines only
   *  those that can be set up at once and that none of the engines runs. */
  const installedPackages = (): InstalledPackage[] => {
    const r = resourceView();
    if (!r) return [];
    const weighted = (p: InstalledPackage) => goWeights(r, p.executable).length > 0;
    const usable = r.inventory.packages.filter((p) => p.usable);
    if (listing) return usable.filter((p) => weighted(p) && packageTarget(p) && !r.setupTargets.some((t) => t.executable === p.executable));
    return usable.sort((a, b) => Number(weighted(b)) - Number(weighted(a)));
  };
  const installedChoice = (): InstalledPackage | undefined => {
    const packages = installedPackages();
    return packages.find((p) => p.executable === installedProgram) ?? packages[0];
  };
  // Installation can succeed even if the first CUDA check fails. The completion
  // identifies the checked executable, including when the same ZIP was installed before.
  const finishChoice = () => {
    const r = resourceView(), outcome = r?.lastOutcome;
    if (!pending || !r || !outcome || outcome.task !== pending.task) return;
    if (pending.way === "package" && outcome.operation === "ImportPackage" &&
        (outcome.status === "done" || (outcome.messageKey === "AutoSetup.packageInstalledCheckFailed" && r.cudaProbe?.passed === false))) {
      importedPackage = r.inventory.packages.find((p) => p.usable && p.executable === r.verificationExecutable) ?? null;
    }
    pending = null;
  };
  let drawn = "";

  /** Beside engines they are kept unless the user adds the folder's package. Without any, the
   *  chosen way, else the proposed one: the download while it runs or while there is a
   *  recommendation, else an existing KataGo (also while this computer is still being detected:
   *  the recommendation, once it comes, proposes the download instead). */
  const way = (): Way => {
    if (listing) return adding && installedChoice() ? "installed" : "keep";
    if (chosen) return chosen;
    const chain = downloadState();
    return (chain && chain.phase !== "failed") || !("reason" in recommendedDownload()) ? "download" : "local";
  };
  // 引擎设置 closed: engines added there from the page without engines are listed at once.
  const settingsClosed = () => {
    if (!pending && (state.view?.settings.engine.engines.length ?? 0) > 0) {
      chosen = null;
      importedPackage = null;
    }
    redraw();
  };

  const draw = (view: WorkbenchView) => {
    const engines = view.settings.engine.engines;
    const r = resourceView();
    const offer = recommendedDownload();
    const chain = downloadState();
    const imported = view.java_import.guide?.engine_ids ?? [];
    const shape = JSON.stringify([engines.map((e) => [e.id, e.name]), view.settings.engine.default_index, view.engine.engines.map((e) => [e.command, e.state]), view.engine.foreground?.index, view.engine.foreground?.ready, view.engine.down?.index,
      "reason" in offer ? offer.reason : [offer.asset.id, offer.model.id, offer.size, offer.present], r?.inventory, r?.setupTargets, folderHeld(), chain?.phase, chain?.reason, r?.chosenEngine, r?.verification?.status, r?.verificationExecutable, pending?.task, importedPackage?.executable, setupBusy(), imported, chosen, adding]);
    if (shape === drawn) return;
    drawn = shape;
    // The page is drawn again: the control that had the focus takes it back.
    const focused = element.contains(document.activeElement) ? (document.activeElement as HTMLElement).dataset.key : undefined;
    element.replaceChildren();
    // Engines set up before the guide's choice took effect are listed; a chain started here keeps
    // its choices on the page while it runs (once it is done or stopped, engines added meanwhile
    // in 引擎设置 are listed).
    listing = engines.length > 0 && (!chain || chain.phase === "done" || chain.phase === "failed") && !pending && !importedPackage && chosen === null;
    if (listing) {
      engineList(element, ctx, view, settingsClosed);
      const note = element.querySelector(":scope > .ds-note")!;
      element.insertBefore(place.element, note);
      const installed = installedItem(() => { adding = true; });
      if (installed) {
        groupTitle(element, product("obHow"));
        const choices = choiceList(element, product("obHow"), "engine", [{ key: "keep", title: product("obKeep"), sub: product("obKeepSub") }, installed]);
        const now = way();
        for (const { radio } of choices) {
          radio.checked = radio.value === now;
          radio.addEventListener("change", () => { adding = radio.value === "installed"; ctx.refresh(); });
        }
        element.append(note);
      }
    } else {
      choicesPage();
    }
    if (focused) element.querySelector<HTMLElement>(`[data-key="${focused}"]`)?.focus();
  };
  /** The choice of a package the folder already has, used without a download; `pick` makes it the
   *  page's choice once one of several packages is chosen. */
  const installedItem = (pick: () => void) => {
    const r = resourceView(), use = installedChoice();
    if (!r || !use) return null;
    const installed = installedPackages(), weights = goWeights(r, use.executable).length;
    const packages = el("select");
    packages.dataset.key = "guide.engine.installed.package";
    packages.setAttribute("aria-label", product("obInstalledPackage"));
    for (const p of installed) packages.append(new Option(installedName(p), p.executable));
    packages.value = use.executable;
    packages.onchange = () => { installedProgram = packages.value; pick(); redraw(); };
    const sub = applying && r.task ? product("obTaskCheck") : product(weights ? "obInstalledSub" : "obInstalledNoWeight", installedName(use), weights);
    return { key: "installed", title: product("obInstalled"), sub, controls: installed.length > 1 ? [packages] : undefined, weights };
  };
  const choicesPage = () => {
    const r = resourceView();
    const offer = recommendedDownload();
    const chain = downloadState();
    pageHead(element, product("obEngineTitle"), product("obEngineLead"));
    machineRows(element);
    element.append(place.element);
    groupTitle(element, product("obHow"));
    const chooseProgram = el("button", "", product("obChooseProgram"));
    chooseProgram.type = "button";
    chooseProgram.dataset.key = "guide.engine.chooseProgram";
    chooseProgram.disabled = setupBusy() || folderHeld();
    chooseProgram.onclick = async () => {
      select("local");
      const result = await guideCommand(() => resourceCommand({ type: "ChooseLocalEngine", choice: { executable: null, config: null, weight: null } }));
      if (result?.type === "Started") pending = { way: "local", task: result.task };
      finishChoice();
      redraw();
    };
    const chooseFile = el("button", "", product("obChooseFile"));
    chooseFile.type = "button";
    chooseFile.dataset.key = "guide.engine.chooseFile";
    chooseFile.disabled = setupBusy() || folderHeld() || !r;
    chooseFile.onclick = async () => {
      if (!r) return;
      select("package");
      importedPackage = null;
      const result = await guideCommand(() => importPackage(r));
      if (result?.type === "Started") pending = { way: "package", task: result.task };
      finishChoice();
      redraw();
    };
    // A file on GitHub no address delivered: 下载源 can be changed before 下载并继续 starts it again.
    const changeSource = el("button", "", product("dlChangeSource"));
    changeSource.type = "button";
    changeSource.dataset.key = "guide.engine.changeSource";
    changeSource.onclick = () => void ctx.openDownloadSource();
    const installed = installedItem(() => { chosen = "installed"; });
    const choices = choiceList(element, product("obHow"), "engine", [
      { key: "download", title: product("obDownload"), sub: "", controls: chain?.phase === "failed" && chain.changeSource ? [changeSource] : undefined },
      ...(installed ? [installed] : []),
      { key: "local", title: product("obLocal"), sub: product("obLocalSub"), controls: [chooseProgram] },
      { key: "package", title: product("obPackage"), sub: product("obPackageSub"), controls: [chooseFile] },
      { key: "later", title: product("obLater"), sub: product("obLaterSub", engineSettingsPath()) },
    ]);
    const choice = (key: Way) => choices.find((c) => c.radio.value === key)!;
    const download = choice("download"), local = choice("local"), pack = choice("package");
    if (installed && !installed.weights) choice("installed").radio.disabled = true;
    // The download's line: what it fetches and its size, how far it is, or why it cannot.
    if (chain && chain.phase !== "failed") download.sub.textContent = chain.phase === "done" ? product("obDownloadDone") : runningText(chain);
    else if ("reason" in offer) { download.sub.textContent = offer.reason; download.radio.disabled = true; }
    else download.sub.textContent = offer.present ? product("obDownloadPresent", offer.packageName, offer.modelName) : product("obDownloadSub", offer.packageName, offer.modelName, offer.size);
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
    const now = way();
    for (const choice of choices) {
      choice.radio.checked = choice.radio.value === now;
      choice.radio.addEventListener("change", () => { if (choice.radio.checked) select(choice.radio.value as Way); });
    }
    const note = el("p", "ds-note", product("obEngineNote"));
    note.append(" ", settingsLink(ctx, "overview", settingsClosed));
    element.append(note);
  };
  /** The folder's row; another folder has other packages, and its engines are to be checked. */
  const followFolder = (view: WorkbenchView) => {
    place.update(view);
    if (view.folder.path === folder) return;
    folder = view.folder.path;
    importedPackage = pending = null;
    adding = false;
    if (chosen === "installed") chosen = null;
  };
  const redraw = () => {
    drawn = "";
    if (state.view) draw(state.view);
    ctx.refresh();
  };
  const select = (next: Way) => {
    chosen = next;
    ctx.refresh();
  };
  /** Engine profiles as saved, to tell whether 确认引擎配置 added or changed one. */
  const profiles = () => JSON.stringify(state.view?.settings.engine.engines ?? []);
  /** 确认引擎配置 for `target`: whether it applied (a profile added or updated). Cancelling either
   *  question, or a refused plan or application, changes no profile. The core publishes the
   *  applied settings before its answer; a view still on its way is waited for briefly. */
  const applySetup = async (target: Parameters<typeof planSetup>[0], weight?: string): Promise<boolean> => {
    const before = profiles();
    await planSetup(target, weight);
    if (profiles() !== before) return true;
    const { promise, resolve } = Promise.withResolvers<void>();
    setTimeout(resolve, 300);
    await promise;
    return profiles() !== before;
  };
  if (state.view) {
    place.update(state.view);
    draw(state.view);
  }

  return {
    element,
    update(view) {
      finishChoice();
      followFolder(view);
      draw(view);
    },
    shown() {
      if (state.view) draw(state.view);
      place.shown();
    },
    primary() {
      const chain = downloadState();
      const now = way();
      if (now === "keep" || now === "later") return { label: product("obNext"), enabled: true };
      if (now === "download") {
        const running = !!chain && chain.phase !== "failed", offer = recommendedDownload(), ready = !("reason" in offer);
        return { label: running || (ready && offer.present) ? product("obNext") : product("obDownloadContinue"), enabled: running || (ready && !folderHeld()) };
      }
      const r = resourceView();
      if (now === "installed") {
        const use = installedChoice(), target = use && packageTarget(use);
        return { label: product("obNext"), enabled: !!r && !!target && !setupBusy() && !folderHeld() && goWeights(r, target.executable).length > 0 };
      }
      const target = now === "local" ? r?.chosenEngine : importedPackage && packageTarget(importedPackage);
      return { label: product("obNext"), enabled: !pending && !folderHeld() && canChooseSetup(target ?? null) };
    },
    async commit() {
      const r = resourceView();
      const now = way();
      if (now === "keep" || now === "later") return true;
      if (now === "download") {
        const chain = downloadState();
        if (chain && chain.phase !== "failed") return true;
        const offer = recommendedDownload();
        if ("reason" in offer) return false;
        startRecommendedDownload(offer.asset, offer.model, offer.packageName, offer.modelName);
        return true;
      }
      // Only a profile actually applied goes on; 取消 or a refusal keeps the page.
      if (now === "installed") {
        const use = installedChoice(), target = use && packageTarget(use);
        if (!target) return false;
        applying = true;
        try {
          // The weight first offered is the folder's too, not the one of an engine there is.
          const applied = await applySetup(target, listing && r ? goWeights(r, target.executable)[0]?.path : undefined);
          if (applied) adding = false;
          return applied;
        } finally {
          applying = false;
        }
      }
      if (now === "local" && r?.chosenEngine) return applySetup(r.chosenEngine, r.chosenWeight ?? undefined);
      const target = importedPackage && packageTarget(importedPackage);
      if (now === "package" && target) return applySetup(target);
      return false;
    },
  };
}
