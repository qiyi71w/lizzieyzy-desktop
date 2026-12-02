// Java KataGoAutoSetupDialog.createWeightsSection / createWeightCatalogBlock.
import { run, state } from "../app";
import type { Model, ResourceItem, ResourcesView } from "../contract/generated";
import { icon } from "../design/icons";
import { ask } from "../dialogs";
import { product, registerProduct, t } from "../i18n";
import { tagged, type SetupCard, type SetupContext } from "./card";
import { currentTarget, officialWeightRows, packageTarget, planSetup, resourceCommand, resourceShape, resourceView, setupStatus, starts, taskPlace, taskProgress, weightOnlyTarget } from "./dialog";
import { action, actions, node, notice, resourceText, section, size } from "./setupText";

/** The catalog's purpose tiers, after the model family in a row's name, so two models of one
 *  family (10B balanced and 10B lightweight) read apart; the words of the recommendation cards.
 *  katagotraining's 最新 marker (Java's AutoSetup.recommendedLatest reads 最新推荐 in Chinese and is
 *  no recommendation), and what to do when the official list cannot load. */
registerProduct({
  ZhCn: { setupTierStrongest: "棋力优先", setupTierBalanced: "速度均衡", setupTierLightweight: "轻量快速", setupLatestNetwork: "最新", setupRemoteRetry: "检查网络或网络代理设置后，点刷新按钮重试。" },
  ZhTw: { setupTierStrongest: "棋力優先", setupTierBalanced: "速度均衡", setupTierLightweight: "輕量快速", setupLatestNetwork: "最新", setupRemoteRetry: "檢查網路或網路代理設定後，點重新整理按鈕重試。" },
  EnUs: { setupTierStrongest: "strength first", setupTierBalanced: "balanced speed", setupTierLightweight: "lightweight fast", setupLatestNetwork: "Latest", setupRemoteRetry: "Check the network or the proxy setting, then refresh to try again." },
  JaJp: { setupTierStrongest: "棋力優先", setupTierBalanced: "速度バランス", setupTierLightweight: "軽量・高速", setupLatestNetwork: "最新", setupRemoteRetry: "ネットワークまたはプロキシの設定を確認してから、更新ボタンで再試行してください。" },
  KoKr: { setupTierStrongest: "기력 우선", setupTierBalanced: "속도 균형", setupTierLightweight: "경량 고속", setupLatestNetwork: "최신", setupRemoteRetry: "네트워크 또는 프록시 설정을 확인한 뒤 새로 고침 버튼으로 다시 시도하세요." },
  ThTh: { setupTierStrongest: "เน้นความแข็งแกร่ง", setupTierBalanced: "สมดุลความเร็ว", setupTierLightweight: "เบาและเร็ว", setupLatestNetwork: "ล่าสุด", setupRemoteRetry: "ตรวจสอบเครือข่ายหรือการตั้งค่าพร็อกซี แล้วกดปุ่มรีเฟรชเพื่อลองอีกครั้ง" },
});

/** The catalog ids the core's 快速曲线轻量模型 and HumanSL downloads run under (their task's item). */
const QUICK_MODEL = "b10-lightweight", HUMAN_SL_MODEL = "humansl-b18c384nbt-v0";

/** A catalog model as the list, its details, the download question and the window's footer name
 *  it: its family and, for a tiered model, its tier. */
export function modelName(model: Model): string {
  const tiers: Record<string, string> = { strongest: product("setupTierStrongest"), balanced: product("setupTierBalanced"), lightweight: product("setupTierLightweight") };
  return tiers[model.tier] ? `${model.displayFamily} · ${tiers[model.tier]}` : model.displayFamily;
}

/** A row of the official table (a katagotraining network) or of the custom one (a weight file). */
interface WeightRow {
  id: string;
  name: string;
  transformer: boolean;
  elo: string;
  date: string;
  bytes: number | bigint | null;
  /** The file of this weight here: the weight in use, or one in the weights folder. */
  path: string | null;
  inUse: boolean;
  item: ResourceItem | null;
  url: string;
  strongest: boolean;
  latest: boolean;
}
/** The official list's loading or its failure with the reason, above the table. */
function remoteNote(r: ResourcesView): HTMLElement | null {
  if (r.remoteStatus !== "refreshing" && !r.remoteStatus.startsWith("AutoSetup.")) return null;
  const note = node("div", "", "setup-remote");
  note.dataset.key = "setup.weight.remote"; note.setAttribute("role", "status");
  if (r.remoteStatus === "refreshing") note.append(node("p", t("AutoSetup.loadingRemote"), "setup-hint"));
  else note.append(node("p", resourceText(r.remoteStatus), "setup-warning"), node("small", [r.remoteDetail, product("setupRemoteRetry")].filter(Boolean).join("\n")));
  return note;
}
/** The weight table in its scrolling box: a row per weight, `selected` highlighted, a row's name
 *  choosing it. */
function weightTable(rows: WeightRow[], selected: string, choose: (id: string) => void): HTMLElement {
  const wrap = node("div", "", "setup-weight-table-wrap"), table = node("table", "", "setup-weight-table"), head = node("thead"), header = node("tr");
  wrap.dataset.key = "setup.weight.table";
  for (const label of [t("AutoSetup.weightColumnModel"), t("AutoSetup.transformerBadge"), t("AutoSetup.weightColumnElo"), t("AutoSetup.weightColumnReleaseDate"), t("AutoSetup.weightColumnStatus")]) header.append(node("th", label));
  head.append(header); table.append(head); const tbody = node("tbody");
  for (const w of rows) {
    const tr = node("tr"); tr.classList.toggle("selected", w.id === selected);
    // The name, then its 官网最强 / 最新 markers flowing after it (part of the row's name to a reader).
    const model = node("td"), select = action(`setup.weight.select.${w.id}`, w.name, () => choose(w.id));
    select.title = w.url || w.path || w.name;
    for (const [on, mark, text] of [[w.strongest, "strongest", t("AutoSetup.officialStrongestBadge")], [w.latest, "latest", product("setupLatestNetwork")]] as const) {
      if (!on) continue;
      const tag = tagged(node("span", text), "neutral"); tag.dataset.key = `setup.weight.mark.${mark}.${w.id}`; select.append(" ", tag);
    }
    model.append(select);
    const badge = node("td"); badge.append(tagged(node("span", w.transformer ? "TF" : "CNN"), "neutral"));
    // katagotraining's rating without its game count; the tooltip and the details have both.
    const elo = node("td", w.elo.replace(/\s*-\s*\([^)]*\)\s*$/, "") || "—"); elo.dataset.key = `setup.weight.elo.${w.id}`; elo.title = w.elo;
    const status = w.inUse ? tagged(node("span", t("AutoSetup.currentlyUsingShort")), "ready") : w.path ? tagged(node("span", t("AutoSetup.downloaded")), "neutral") : node("span", t("AutoSetup.notDownloaded"));
    status.dataset.key = `setup.weight.status.${w.id}`;
    // While it downloads the state reads 下载中 N%; a download started elsewhere stops here.
    const statusCell = node("td"); statusCell.append(w.item ? taskProgress(status, w.id) : status);
    if (w.item) taskPlace(statusCell, "download", w.id);
    tr.append(model, badge, elo, node("td", w.date.slice(0, 10)), statusCell); tbody.append(tr);
  }
  table.append(tbody); wrap.append(table);
  return wrap;
}
export function weightsCard(_ctx: SetupContext): SetupCard {
  const element = node("div", "", "setup-weights");
  let tab: "official" | "custom" = "official", selected = "", pickedCard = "", reveal = true, last = "", lastOfficial: unknown = null;
  let table: { source: unknown; selected: string; wrap: HTMLElement } | null = null;
  const render = () => {
    const r = resourceView(); if (!r) return;
    last = resourceShape(r); lastOfficial = officialWeightRows();
    const scrollTop = element.querySelector<HTMLElement>(".setup-weight-table-wrap")?.scrollTop ?? 0;
    element.replaceChildren();
    element.append(node("h2", t("AutoSetup.weightsTitle")), node("p", t("AutoSetup.weightsSubtitle"), "setup-hint"));
    const current = node("div", "", "setup-current-weight");
    current.append(node("span", t("AutoSetup.currentWeight")), node("strong", r.currentSetup.modelName ?? t("AutoSetup.notFound")),
      tagged(node("span", r.currentSetup.weight ? t("AutoSetup.currentlyUsingShort") : t("AutoSetup.notReady")), r.currentSetup.weight ? "ready" : "missing"));
    element.append(current, notice());
    const target = currentTarget() ?? r.inventory.packages.filter((p) => p.usable).map(packageTarget).find((p) => p !== null) ?? weightOnlyTarget();
    const installed = target && r.inventory.packages.find((p) => p.executable === target.executable);
    const version = installed?.receipt.version ?? (target?.executable === r.currentSetup.executable ? r.currentSetup.engineVersion : r.verification?.version);
    const versionParts = version?.replace(/^v/, "").split(".").map(Number);
    const supportsTransformer = !!versionParts && (versionParts[0] > 1 || versionParts[0] === 1 && versionParts[1] >= 17);
    const recommendations = node("div", "", "setup-recommendations");
    const labels: Record<string, string> = { balanced: t("AutoSetup.recommendationBalanced"), strongest: t("AutoSetup.recommendationStrongest"), lightweight: t("AutoSetup.recommendationLightweight") };
    for (const recommendation of r.recommendation?.models ?? []) {
      const model = r.models.find((m) => m.id === recommendation.id); if (!model) continue;
      const card = node("article", "", "setup-recommendation");
      const button = action(`setup.weight.recommend.${model.id}`, "", () => { pickedCard = model.id; render(); });
      button.className = "setup-recommendation-select"; button.append(node("strong", labels[recommendation.tier] ?? model.displayFamily), node("small", resourceText(recommendation.hintKey)), node("small", `${model.displayFamily} · ${size(model.sizeBytes)} · ${model.publishedAt}`));
      // By model identity: a copy anywhere that is in use counts.
      const presence = r.modelPresence[model.id], weight = presence?.path ?? null, inUse = !!presence?.inUse;
      const incompatible = model.architecture === "transformer" && !supportsTransformer;
      // The profile to update is chosen in the confirmation; the core judges that profile's
      // engine and says why when it cannot take this weight.
      const use = starts(action(`setup.weight.recommend.${model.id}.action`, inUse ? t("AutoSetup.currentlyUsingShort") : weight ? t("AutoSetup.useWeight") : t("AutoSetup.downloadShort"), async () => {
        if (weight && target) await planSetup(target, "Weight", weight);
        else if (!weight && await ask(t("AutoSetup.title"), node("p", product("setupDownloadConfirm", modelName(model), size(model.sizeBytes))), t("AutoSetup.downloadShort"), product("cancel"), true)) await resourceCommand({ type: "Download", item: { type: "Model", model: model.id } }, `setup.weight.recommend.${model.id}.action`);
      }, !inUse && (!weight || !!target)));
      taskPlace(use, "download", model.id);
      if (weight && incompatible && !inUse) use.title = t("AutoSetup.transformerRequires117");
      card.append(button, use); card.classList.toggle("selected", pickedCard === model.id); recommendations.append(card);
    }
    element.append(recommendations, node("h3", t("AutoSetup.moreWeights")));
    const catalog = section(""), tabs = node("div", "", "setup-weight-tabs");
    for (const [id, title] of [["official", t("AutoSetup.officialWeightTab")], ["custom", t("AutoSetup.customWeightTab")]] as const) {
      const button = action(`setup.weight.tab.${id}`, title, () => { tab = id; selected = ""; render(); });
      button.classList.add("setup-segment"); button.classList.toggle("selected", id === tab); button.setAttribute("aria-pressed", String(id === tab)); tabs.append(button);
    }
    // 刷新 as its icon; its name and tooltip are the refresh's full name. One list load at a time.
    const reload = action("setup.weight.reload", "", () => tab === "official" ? resourceCommand({ type: "RefreshRemoteWeights" }) : resourceCommand({ type: "Inspect", refresh: true }, "setup.weight.reload"), tab !== "official" || r.remoteStatus !== "refreshing");
    // The official list loads beside a task; the custom tab's 刷新 is a check of this computer.
    if (tab === "custom") starts(reload);
    reload.className = "setup-icon-button"; reload.append(icon("refresh"));
    reload.title = t("AutoSetup.refreshOfficialWeights"); reload.setAttribute("aria-label", t("AutoSetup.refreshOfficialWeights")); tabs.append(reload); catalog.append(tabs);
    const rows: WeightRow[] = [], official = officialWeightRows();
    if (tab === "official") {
      const note = remoteNote(r); if (note) catalog.append(note);
      // katagotraining's list as loaded; Rust leaves out the recommendation cards' weights.
      for (const { weight: w, presence } of official) {
        rows.push({ id: w.name, name: w.name, transformer: w.transformer, elo: w.elo || "—", date: w.publishedAt, bytes: w.sizeBytes, path: presence.path, inUse: presence.inUse,
          item: { type: "OnlineWeight", name: w.name }, url: w.downloadUrl, strongest: w.recommended, latest: w.latest });
      }
    } else {
      for (const w of r.inventory.weights.filter((w) => !w.catalogModelId)) {
        const name = w.modelName ?? w.path.split(/[\\/]/).at(-1) ?? w.path;
        rows.push({ id: w.path, name, transformer: /tflrs|^kata1-tf[23]-b\d+c\d+-/i.test(name), elo: "—", date: "—", bytes: w.size, path: w.path, inUse: w.path === r.currentSetup.weight,
          item: null, url: "", strongest: false, latest: false });
      }
    }
    if (!rows.some((w) => w.id === selected)) {
      selected = (rows.find((w) => w.inUse) ?? rows.find((w) => w.strongest) ?? rows[0])?.id ?? "";
      reveal = true;
    }
    let tableWrap: HTMLElement | null = null;
    if (rows.length || tab === "custom") {
      // Progress updates re-render the page several times a second; the table (about a thousand
      // rows) is rebuilt only when Rust sends a new official table, or the few custom rows change.
      const source = tab === "official" ? official : rows.map((w) => [w.id, w.path, w.inUse].join("\t")).join("\n");
      if (table?.source !== source || table.selected !== selected) table = { source, selected, wrap: weightTable(rows, selected, (id) => { selected = id; render(); }) };
      tableWrap = table.wrap; catalog.append(tableWrap);
    }
    if (!rows.length && (tab === "custom" || r.remoteStatus === "done")) catalog.append(node("p", tab === "custom" ? t("AutoSetup.noCustomWeights") : t("AutoSetup.noRemoteWeights"), "setup-hint"));
    const chosen = rows.find((w) => w.id === selected), details = node("div", "", "setup-weight-details");
    const info = node("div");
    if (chosen) {
      info.append(node("strong", chosen.name));
      info.title = chosen.url || chosen.path || "";
      const marks = [chosen.strongest && t("AutoSetup.officialStrongestBadge"), chosen.latest && product("setupLatestNetwork")];
      const facts = [chosen.transformer ? t("AutoSetup.transformerBadge") : "CNN", `Elo ${chosen.elo}`, chosen.bytes != null && size(chosen.bytes), chosen.date, ...marks];
      info.append(node("p", facts.filter(Boolean).join(" · "), "setup-hint"));
      if (chosen.url) info.append(node("small", `${product("setupSource")}: ${chosen.url}`));
    }
    details.append(info);
    // Shown for the engine in use; the confirmation may update another profile, which the core judges.
    if (chosen?.transformer && !supportsTransformer) info.append(node("p", t("AutoSetup.transformerRequires117"), "setup-warning"));
    const download = starts(action("setup.weight.download", t("AutoSetup.downloadShort"), async () => {
      if (!chosen?.item) return;
      if (await ask(t("AutoSetup.title"), node("p", product("setupDownloadConfirm", chosen.name, size(chosen.bytes))), t("AutoSetup.downloadShort"), product("cancel"), true)) await resourceCommand({ type: "Download", item: chosen.item }, "setup.weight.download");
    }, !!chosen?.item && !chosen.path));
    // The details follow the selected row: they stop only that row's download.
    if (chosen) taskPlace(download, "download", chosen.id);
    const use = starts(action("setup.weight.use", chosen?.inUse ? t("AutoSetup.currentlyUsingShort") : t("AutoSetup.useWeight"), () => target && chosen?.path ? planSetup(target, "Weight", chosen.path) : undefined, !!target && !!chosen?.path && !chosen.inUse));
    const importWeight = starts(action("setup.weight.import", t("AutoSetup.importWeight"), () => resourceCommand({ type: "ImportWeight", path: null }, "setup.weight.import")));
    importWeight.title = t("AutoSetup.importWeightFilter");
    // The selected weight's next step: download it, or use it once it is here.
    (!download.disabled ? download : !use.disabled ? use : null)?.classList.add("primary");
    actions(details, download, use, importWeight);
    catalog.append(details);
    element.append(catalog);
    element.append(quickModelCard());
    element.append(humanSlModelCard());
    // A rebuilt table keeps where the user scrolled; a selection made for them (the weight in use,
    // else 官网最强) is scrolled into view once it is laid out.
    if (tableWrap?.isConnected) {
      const row = tableWrap.querySelector<HTMLElement>("tr.selected");
      tableWrap.scrollTop = reveal && row ? row.offsetTop - (tableWrap.clientHeight - row.offsetHeight) / 2 : scrollTop;
      reveal = false;
    }
  };
  // Opening the page loads katagotraining's list (Rust starts nothing while a load runs).
  void resourceCommand({ type: "RefreshRemoteWeights" });
  let lastModels = "";
  return { element, update(view) {
    const r = resourceView(), models = JSON.stringify([view.settings.quick_model, view.settings.human_sl.model]);
    if (r && (resourceShape(r) !== last || officialWeightRows() !== lastOfficial) || models !== lastModels) { lastModels = models; render(); }
  } };
}

/** HumanSL 人类权重 (KataGoAutoSetupDialog.createHumanSlModelBlock / renderHumanSlModel,
 *  java:1560-1583, 2565-2587): the description with the release, a status tag, 按需下载 while the
 *  model is missing and 导入 HumanSL 模型 (importHumanSlModel, java:3862-3908). */
function humanSlModelCard(): HTMLElement {
  const model = state.view?.settings.human_sl.model ?? { status: "Missing" as const, path: null };
  const installed = model.status === "Installed";
  const card = section(t("AutoSetup.humanSlModel"), `${t("AutoSetup.humanSlModelDescription")}  ·  ${t("AutoSetup.humanSlModelRelease")}`);
  card.querySelector("p")!.title = installed && model.path ? model.path : t("AutoSetup.humanSlModelMissing");
  const tag = tagged(node("span", installed ? t("AutoSetup.humanSlModelDownloaded") : t("AutoSetup.notDownloaded")), installed ? "ready" : "missing");
  tag.dataset.key = "setup.humansl.status";
  const importButton = starts(action("setup.humansl.import", t("AutoSetup.importHumanSlModel"), () => resourceCommand({ type: "ImportHumanSlModel", path: null }, "setup.humansl.import")));
  importButton.title = t("AutoSetup.importHumanSlModel");
  if (installed) actions(card, tag, importButton);
  // A download started by AI 陪练 or 棋力评估 stops here too.
  else actions(card, tag, taskPlace(starts(action("setup.humansl.download", t("AutoSetup.downloadOnDemand"), () => resourceCommand({ type: "Download", item: { type: "HumanSlModel" } }, "setup.humansl.download"))), "download", HUMAN_SL_MODEL), importButton);
  return card;
}

/** 快速曲线轻量模型 (KataGoAutoSetupDialog.renderQuickAnalysisModel, java:2589-2622): a status tag,
 *  按需下载 while it is missing, else the 自动使用 check box (disabled until KataGo 1.17). */
function quickModelCard(): HTMLElement {
  const quick = state.view?.settings.quick_model ?? { status: "Missing" as const, path: null, enabled: false };
  const card = section(t("AutoSetup.quickAnalysisModel"), t("AutoSetup.quickAnalysisModelDescription"));
  card.querySelector("p")!.title = quick.status !== "Missing" && quick.path ? quick.path : t("AutoSetup.quickAnalysisModelMissing");
  const [text, tone] = quick.status === "Missing" ? [t("AutoSetup.notDownloaded"), "missing"] as const
    : quick.status === "RequiresKataGo117" ? [t("AutoSetup.quickAnalysisModelRequires117"), "missing"] as const
    : quick.status === "Enabled" ? [t("AutoSetup.quickAnalysisModelEnabled"), "ready"] as const
    : [t("AutoSetup.quickAnalysisModelInstalled"), "neutral"] as const;
  const tag = tagged(node("span", text), tone); tag.dataset.key = "setup.quick.status";
  if (quick.status === "Missing") {
    actions(card, tag, taskPlace(starts(action("setup.quick.download", t("AutoSetup.downloadOnDemand"), () => resourceCommand({ type: "Download", item: { type: "QuickModel" } }, "setup.quick.download"))), "download", QUICK_MODEL));
    return card;
  }
  const use = node("label", "", "setup-quick-use"), box = node("input");
  box.type = "checkbox"; box.dataset.key = "setup.quick.enabled"; box.checked = quick.enabled; box.disabled = quick.status === "RequiresKataGo117" && !quick.enabled;
  box.onchange = async () => {
    const enabled = box.checked;
    const result = await run({ type: "SetQuickModelEnabled", enabled });
    if (!result || result.type === "Refused") { box.checked = !enabled; return; }
    setupStatus(enabled ? t("AutoSetup.quickAnalysisModelEnabledMessage") : t("AutoSetup.quickAnalysisModelDisabledMessage"));
  };
  use.append(box, t("AutoSetup.quickAnalysisModelUse"));
  actions(card, tag, use);
  return card;
}
