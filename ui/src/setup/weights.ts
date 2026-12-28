// Java KataGoAutoSetupDialog.createWeightsSection / createWeightCatalogBlock.
import { run, state } from "../app";
import type { ResourceItem, ResourcesView } from "../contract/generated";
import { icon } from "../design/icons";
import { ask } from "../dialogs";
import { product, registerProduct, t } from "../i18n";
import { tagged, type SetupCard, type SetupContext } from "./card";
import { officialWeightRows, openEngineSettings, planWeight, resourceCommand, resourceShape, resourceView, setupStatus, starts, taskPlace, taskProgress, taskSpot, weightTargets } from "./dialog";
import { action, actions, node, resourceText, section, size } from "./setupText";
import { architectureBadge, architectureName, customArchitecture, modelName, recommendationHint, recommendationTitle, WEIGHT_TEXT, type Architecture } from "./weightText";

registerProduct(WEIGHT_TEXT);
/** katagotraining's 最新 marker (Java's AutoSetup.recommendedLatest reads 最新推荐 in Chinese and is
 *  no recommendation); what to do when the official list cannot load; the page head's engine (the
 *  running engine, else the default engine); the KataGo 1.17 requirement of Transformer weights and
 *  the quick-curve model; the table's 架构 column and a weight's 架构 and 来源 in its details; the
 *  files 导入自定义权重 takes (Java's AutoSetup.importWeightFilter names KataGo's two only). */
registerProduct({
  ZhCn: {
    setupLatestNetwork: "最新", setupRemoteRetry: "检查网络或网络代理设置后，点刷新按钮重试。",
    wtUsedBy: "使用此权重的引擎条目：{0}",
    wtTransformer117: "该 Transformer 权重需要 KataGo 1.17 或更高版本。", wtRequires117: "需要 KataGo 1.17 或更高版本。",
    wtNoWeightTarget: "没有可替换权重的引擎条目。请先在「{0}」或「{1}」中添加引擎。",
    wtArchitecture: "架构", wtArchitectureFact: "架构 {0}", wtSource: "来源：{0}",
    wtImportTypes: "权重文件 (*.bin.gz, *.txt.gz, *.onnx)",
  },
  ZhTw: {
    setupLatestNetwork: "最新", setupRemoteRetry: "檢查網路或網路代理設定後，點重新整理按鈕重試。",
    wtUsedBy: "使用此權重的引擎條目：{0}",
    wtTransformer117: "此 Transformer 權重需要 KataGo 1.17 或更新版本。", wtRequires117: "需要 KataGo 1.17 或更新版本。",
    wtNoWeightTarget: "沒有可替換權重的引擎條目。請先在「{0}」或「{1}」中新增引擎。",
    wtArchitecture: "架構", wtArchitectureFact: "架構 {0}", wtSource: "來源：{0}",
    wtImportTypes: "權重檔 (*.bin.gz, *.txt.gz, *.onnx)",
  },
  EnUs: {
    setupLatestNetwork: "Latest", setupRemoteRetry: "Check the network or the proxy setting, then refresh to try again.",
    wtUsedBy: "Engine entries using it: {0}",
    wtTransformer117: "This Transformer weight requires KataGo 1.17 or later.", wtRequires117: "Requires KataGo 1.17 or later.",
    wtNoWeightTarget: "No engine entry can have its weight replaced. Add an engine in “{0}” or “{1}” first.",
    wtArchitecture: "Architecture", wtArchitectureFact: "Architecture {0}", wtSource: "Source: {0}",
    wtImportTypes: "Weight files (*.bin.gz, *.txt.gz, *.onnx)",
  },
  JaJp: {
    setupLatestNetwork: "最新", setupRemoteRetry: "ネットワークまたはプロキシの設定を確認してから、更新ボタンで再試行してください。",
    wtUsedBy: "このウェイトを使うエンジン項目：{0}",
    wtTransformer117: "この Transformer ウェイトには KataGo 1.17 以降が必要です。", wtRequires117: "KataGo 1.17 以降が必要です。",
    wtNoWeightTarget: "ウェイトを置き換えられるエンジン項目がありません。先に「{0}」または「{1}」でエンジンを追加してください。",
    wtArchitecture: "アーキテクチャ", wtArchitectureFact: "アーキテクチャ {0}", wtSource: "提供元：{0}",
    wtImportTypes: "ウェイト ファイル (*.bin.gz、*.txt.gz、*.onnx)",
  },
  KoKr: {
    setupLatestNetwork: "최신", setupRemoteRetry: "네트워크 또는 프록시 설정을 확인한 뒤 새로 고침 버튼으로 다시 시도하세요.",
    wtUsedBy: "이 가중치를 쓰는 엔진 항목: {0}",
    wtTransformer117: "이 Transformer 가중치는 KataGo 1.17 이상이 필요합니다.", wtRequires117: "KataGo 1.17 이상이 필요합니다.",
    wtNoWeightTarget: "가중치를 바꿀 수 있는 엔진 항목이 없습니다. 먼저 “{0}” 또는 “{1}”에서 엔진을 추가하세요.",
    wtArchitecture: "아키텍처", wtArchitectureFact: "아키텍처 {0}", wtSource: "출처: {0}",
    wtImportTypes: "가중치 파일(*.bin.gz, *.txt.gz, *.onnx)",
  },
  ThTh: {
    setupLatestNetwork: "ล่าสุด", setupRemoteRetry: "ตรวจสอบเครือข่ายหรือการตั้งค่าพร็อกซี แล้วกดปุ่มรีเฟรชเพื่อลองอีกครั้ง",
    wtUsedBy: "เอนจินในรายการที่ใช้โมเดลนี้: {0}",
    wtTransformer117: "โมเดล Transformer นี้ต้องใช้ KataGo 1.17 หรือใหม่กว่า", wtRequires117: "ต้องใช้ KataGo 1.17 หรือใหม่กว่า",
    wtNoWeightTarget: "ไม่มีเอนจินในรายการที่เปลี่ยนโมเดลได้ โปรดเพิ่มเอนจินใน “{0}” หรือ “{1}” ก่อน",
    wtArchitecture: "สถาปัตยกรรม", wtArchitectureFact: "สถาปัตยกรรม {0}", wtSource: "ที่มา: {0}",
    wtImportTypes: "ไฟล์โมเดล (*.bin.gz, *.txt.gz, *.onnx)",
  },
});

/** The catalog ids the core's 快速曲线轻量模型 and HumanSL downloads run under (their task's item). */
const QUICK_MODEL = "b10-lightweight", HUMAN_SL_MODEL = "humansl-b18c384nbt-v0";

/** 使用中 (GLOSSARY): engine profiles of the engine list use this weight. The tag names them in
 *  its tooltip; it says nothing about what 使用此权重 may do. */
function usedTag(usedBy: readonly string[]): HTMLElement {
  const tag = tagged(node("span", t("AutoSetup.currentlyUsingShort")), "ready");
  const engines = state.view?.settings.engine.engines ?? [];
  const names = usedBy.map((id) => engines.find((e) => e.id === id)?.name || id);
  tag.title = product("wtUsedBy", new Intl.ListFormat(document.documentElement.lang || undefined, { type: "conjunction" }).format(names));
  return tag;
}

/** A KataGo 1.17 requirement: the sentence, and when the engine's version is known to be older, the
 *  way to the engine packages that have a newer one. */
function versionNote(key: string, text: string, older: boolean): HTMLElement {
  const note = node("div", "", "setup-version-note"); note.dataset.key = key;
  note.append(node("p", text, "setup-warning"));
  if (older) note.append(starts(action(`${key}.packages`, product("ovGoToPackages"), () => openEngineSettings("packages"))));
  return note;
}

/** A row of the official table (a katagotraining network) or of the custom one (a weight file). */
interface WeightRow {
  id: string;
  name: string;
  /** The list's architecture, or the one the file's model name gives; none without either. */
  architecture: Architecture | null;
  elo: string;
  date: string;
  bytes: number | bigint | null;
  /** The file of this weight here: a profile's, or one in the weights folder. */
  path: string | null;
  /** The engine profiles that use it. */
  usedBy: readonly string[];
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
  wrap.dataset.key = "setup.weight.table"; header.dataset.key = "setup.weight.header";
  for (const label of [t("AutoSetup.weightColumnModel"), product("wtArchitecture"), t("AutoSetup.weightColumnElo"), t("AutoSetup.weightColumnReleaseDate"), t("AutoSetup.weightColumnStatus")]) header.append(node("th", label));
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
    // The architecture where the list or the file gives one; a dash, as for an unknown Elo, else.
    const badgeText = architectureBadge(w.architecture), badge = node("td", badgeText ? "" : "—");
    if (badgeText) badge.append(tagged(node("span", badgeText), "neutral"));
    badge.dataset.key = `setup.weight.architecture.${w.id}`;
    // katagotraining's rating without its game count; the tooltip and the details have both.
    const elo = node("td", w.elo.replace(/\s*-\s*\([^)]*\)\s*$/, "") || "—"); elo.dataset.key = `setup.weight.elo.${w.id}`; elo.title = w.elo;
    const status = w.usedBy.length ? usedTag(w.usedBy) : w.path ? tagged(node("span", t("AutoSetup.downloaded")), "neutral") : node("span", t("AutoSetup.notDownloaded"));
    status.dataset.key = `setup.weight.status.${w.id}`;
    // While it downloads the state reads 下载中 N%; a download started elsewhere stops here.
    const statusCell = node("td"); statusCell.append(w.item ? taskProgress(status, w.id) : status);
    if (w.item) taskPlace(statusCell, "download", w.id);
    const date = node("td", w.date.slice(0, 10)); date.dataset.key = `setup.weight.date.${w.id}`;
    tr.append(model, badge, elo, date, statusCell); tbody.append(tr);
  }
  table.append(tbody); wrap.append(table);
  return wrap;
}
export function weightsCard(_ctx: SetupContext): SetupCard {
  const element = node("div", "", "setup-weights");
  let tab: "official" | "custom" = "official", selected = "", reveal = true, last = "", lastOfficial: unknown = null;
  let table: { source: unknown; selected: string; names: string; wrap: HTMLElement } | null = null;
  /** The profiles' weight files last asked about: the core reads weight headers off the UI thread
   *  on request, and profiles may change while the window is open. */
  let headerAsked: string | null = null;
  const render = () => {
    const r = resourceView(); if (!r) return;
    last = resourceShape(r); lastOfficial = officialWeightRows();
    const scrollTop = element.querySelector<HTMLElement>(".setup-weight-table-wrap")?.scrollTop ?? 0;
    element.replaceChildren();
    element.append(node("h2", t("AutoSetup.weightsTitle")), node("p", t("AutoSetup.weightsSubtitle"), "setup-hint"));
    // Each profile's weight is matched by its header, which the core reads off the UI thread on
    // request; profiles change while the window is open.
    const files = Object.keys(r.weightUsers).join("\n");
    if (files && headerAsked !== files) { headerAsked = files; void run({ type: "Tuning", op: { type: "Refresh" } }); }
    // 使用此权重 replaces the weight of an entry naming -model once; without one it leads to where
    // engines are added.
    const usable = (weight: string) => weightTargets(r, weight).length > 0;
    const noTarget = product("wtNoWeightTarget", t("AutoSetup.navPackages"), t("AutoSetup.navEngineList"));
    const unavailable = () => weightTargets(r).length ? resourceText("AutoSetup.setupInvalid") : noTarget;
    const recommendations = node("div", "", "setup-recommendations");
    for (const recommendation of r.recommendation?.models ?? []) {
      const model = r.models.find((m) => m.id === recommendation.id); if (!model) continue;
      const card = node("article", "", "setup-recommendation");
      const text = node("div", "", "setup-recommendation-text"); text.dataset.key = `setup.weight.recommend.${model.id}`;
      // Title and note from the catalog entry; （推荐） on the catalog's default model.
      const title = node("strong", recommendationTitle(product, model, recommendation.isDefault)); title.dataset.key = `setup.weight.recommend.${model.id}.title`;
      text.append(title, node("small", recommendationHint(product, model)), node("small", `${model.displayFamily} · ${size(model.sizeBytes)} · ${model.publishedAt}`));
      // By model identity: a copy anywhere that a profile uses counts.
      const presence = r.modelPresence[model.id], weight = presence?.path ?? null, usedBy = presence?.usedBy ?? [];
      const canUse = !weight || usable(weight);
      const use = starts(action(`setup.weight.recommend.${model.id}.action`, weight ? t("AutoSetup.useWeight") : t("AutoSetup.downloadShort"), async () => {
        if (weight) await planWeight(weight, usedBy);
        else if (await ask(t("AutoSetup.title"), node("p", product("setupDownloadConfirm", modelName(product, model), size(model.sizeBytes))), t("AutoSetup.downloadShort"), product("cancel"), true)) await resourceCommand({ type: "Download", item: { type: "Model", model: model.id } }, `setup.weight.recommend.${model.id}.action`);
      }, canUse));
      taskPlace(use, "download", model.id);
      if (!canUse) use.title = unavailable();
      const used = usedBy.length ? [usedTag(usedBy)] : [];
      used.forEach((tag) => { tag.dataset.key = `setup.weight.recommend.${model.id}.used`; });
      card.append(text, ...used, use); recommendations.append(card);
    }
    element.append(recommendations, node("h3", t("AutoSetup.moreWeights")));
    const catalog = section(""), tabs = node("div", "", "setup-weight-tabs");
    for (const [id, title] of [["official", t("AutoSetup.officialWeightTab")], ["custom", t("AutoSetup.customWeightTab")]] as const) {
      const button = action(`setup.weight.tab.${id}`, title, () => { tab = id; selected = ""; render(); });
      button.classList.add("setup-segment"); button.classList.toggle("selected", id === tab); button.setAttribute("aria-pressed", String(id === tab)); tabs.append(button);
    }
    // 刷新 as its icon; its name and tooltip are the refresh's full name. One list load at a time.
    const reload = action("setup.weight.reload", "", () => tab === "official" ? resourceCommand({ type: "RefreshRemoteWeights" }) : resourceCommand({ type: "Inspect", refresh: true }, "setup.weight.reload", { tab: "custom" }), tab !== "official" || r.remoteStatus !== "refreshing");
    // The official list loads beside a task; the custom tab's 刷新 is a check of this computer.
    if (tab === "custom") starts(reload);
    reload.className = "setup-icon-button"; reload.append(icon("refresh"));
    reload.title = t("AutoSetup.refreshOfficialWeights"); reload.setAttribute("aria-label", t("AutoSetup.refreshOfficialWeights")); tabs.append(reload); catalog.append(tabs);
    const rows: WeightRow[] = [], official = officialWeightRows();
    if (tab === "official") {
      const note = remoteNote(r); if (note) catalog.append(note);
      // katagotraining's list as loaded; Rust leaves out the recommendation cards' weights.
      for (const { weight: w, presence } of official) {
        rows.push({ id: w.name, name: w.name, architecture: w.transformer ? "transformer" : "residual", elo: w.elo || "—", date: w.publishedAt, bytes: w.sizeBytes, path: presence.path, usedBy: presence.usedBy,
          item: { type: "OnlineWeight", name: w.name }, url: w.downloadUrl, strongest: w.recommended, latest: w.latest });
      }
    } else {
      for (const w of r.inventory.weights.filter((w) => !w.catalogModelId)) {
        const name = w.modelName ?? w.path.split(/[\\/]/).at(-1) ?? w.path;
        rows.push({ id: w.path, name, architecture: customArchitecture(w), elo: "—", date: "—", bytes: w.size, path: w.path, usedBy: r.weightUsers[w.path] ?? [],
          item: null, url: "", strongest: false, latest: false });
      }
    }
    if (!rows.some((w) => w.id === selected)) {
      selected = (rows.find((w) => w.usedBy.length) ?? rows.find((w) => w.strongest) ?? rows[0])?.id ?? "";
      reveal = true;
    }
    let tableWrap: HTMLElement | null = null;
    if (rows.length || tab === "custom") {
      // Progress updates re-render the page several times a second; the table (about a thousand
      // rows) is rebuilt only when Rust sends a new official table, the few custom rows change (a
      // file replaced at the same path can name another model, or none, once its header is read
      // again), or a profile is renamed (使用中 names them).
      const source = tab === "official" ? official : rows.map((w) => [w.id, w.path, w.name, w.architecture, ...w.usedBy].join("\t")).join("\n");
      const names = JSON.stringify((state.view?.settings.engine.engines ?? []).map((e) => [e.id, e.name]));
      if (table?.source !== source || table.selected !== selected || table.names !== names) table = { source, selected, names, wrap: weightTable(rows, selected, (id) => { selected = id; render(); }) };
      tableWrap = table.wrap; catalog.append(tableWrap);
    }
    if (!rows.length && (tab === "custom" || r.remoteStatus === "done")) catalog.append(node("p", tab === "custom" ? t("AutoSetup.noCustomWeights") : t("AutoSetup.noRemoteWeights"), "setup-hint"));
    const chosen = rows.find((w) => w.id === selected), details = node("div", "", "setup-weight-details");
    const info = node("div");
    if (chosen) {
      info.append(node("strong", chosen.name));
      info.title = chosen.url || chosen.path || "";
      const marks = [chosen.strongest && t("AutoSetup.officialStrongestBadge"), chosen.latest && product("setupLatestNetwork")];
      // Each fact stays whole (官网最强 never splits), Elo with its game count aside.
      const facts = [chosen.architecture && product("wtArchitectureFact", architectureName(chosen.architecture)), `Elo ${chosen.elo}`, chosen.bytes != null && size(chosen.bytes), chosen.date, ...marks].filter((f): f is string => !!f);
      const factLine = node("p", "", "setup-hint"); factLine.dataset.key = "setup.weight.facts";
      facts.forEach((f, i) => factLine.append(...(i ? [" · "] : []), node("span", f, f.startsWith("Elo ") ? "" : "setup-fact")));
      info.append(factLine);
      // 来源: katagotraining.org as a link to the file (the core opens only the listed network's
      // own address); the address is its tooltip.
      if (chosen.url) {
        const source = node("small"), [before, after] = product("wtSource", "{0}").split("{0}"); source.dataset.key = "setup.weight.sourceLine";
        const link = action("setup.weight.source", "katagotraining.org", () => resourceCommand({ type: "OpenWeightSource", name: chosen.name }));
        link.className = "ds-link"; link.title = chosen.url;
        source.append(before, link, after ?? ""); info.append(source);
      }
    }
    details.append(info);
    const download = starts(action("setup.weight.download", t("AutoSetup.downloadShort"), async () => {
      if (!chosen?.item) return;
      // The tab and row as pressed, whatever is shown by the time the task is known.
      const spot = { tab, selected: chosen.id };
      if (await ask(t("AutoSetup.title"), node("p", product("setupDownloadConfirm", chosen.name, size(chosen.bytes))), t("AutoSetup.downloadShort"), product("cancel"), true)) await resourceCommand({ type: "Download", item: chosen.item }, "setup.weight.download", spot);
    }, !!chosen?.item && !chosen.path));
    // The details follow the selected row: they stop only that row's download, and with no row
    // (an empty 自定义 tab) none.
    taskPlace(download, "download", chosen?.id ?? "");
    const canUse = !!chosen?.path && usable(chosen.path);
    const use = starts(action("setup.weight.use", t("AutoSetup.useWeight"), () => chosen?.path ? planWeight(chosen.path, chosen.usedBy) : undefined, canUse));
    if (chosen?.path && !canUse) use.title = unavailable();
    const importWeight = starts(action("setup.weight.import", t("AutoSetup.importWeight"), () => resourceCommand({ type: "ImportWeight", path: null }, "setup.weight.import")));
    importWeight.title = product("wtImportTypes");
    // The selected weight's next step: download it, or use it once it is here and no profile does.
    (!download.disabled ? download : !use.disabled && !chosen?.usedBy.length ? use : null)?.classList.add("primary");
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
  return {
    element,
    update(view) {
      const r = resourceView(), models = JSON.stringify([view.settings.quick_model, view.settings.human_sl.model]);
      if (r && (resourceShape(r) !== last || officialWeightRows() !== lastOfficial) || models !== lastModels) { lastModels = models; render(); }
    },
    // Coming back to the page while a task runs (the footer's line, also in a window opened again):
    // the tab and row it was started on, or for an official weight's download started elsewhere
    // its row, so its 停止 is in view. Switching tabs meanwhile is only looking.
    reveal() {
      const task = resourceView()?.task; if (!task) return;
      const at = taskSpot(task.id) ?? (task.kind === "download" && officialWeightRows().some((w) => w.weight.name === task.item) ? { tab: "official" as const, selected: task.item } : null);
      if (!at?.tab || at.tab === tab && (at.selected === undefined || at.selected === selected)) return;
      tab = at.tab; selected = at.selected ?? ""; reveal = true; render();
    },
  };
}

/** 快速曲线轻量模型 and HumanSL: the title with the state and actions at its end, the description
 *  under it (its tooltip `tip`), then `note`. In that order to a reader; where the window is narrow
 *  the controls follow the description (setup.css). */
function modelSection(key: string, title: string, description: string, tip: string, controls: HTMLElement[], note?: HTMLElement): HTMLElement {
  const el = node("section", "", "setup-section setup-model"), head = node("h3", title), text = node("p", description, "setup-hint"), end = node("div", "", "setup-model-controls");
  el.dataset.key = key; head.dataset.key = `${key}.title`; text.dataset.key = `${key}.text`; end.dataset.key = `${key}.controls`;
  text.title = tip; end.append(...controls);
  el.append(head, text, end);
  if (note) el.append(note);
  return el;
}

/** HumanSL 人类权重 (KataGoAutoSetupDialog.createHumanSlModelBlock / renderHumanSlModel,
 *  java:1560-1583, 2565-2587): no switch, a HumanSL feature loads it when it needs it. Its state, 按需下载
 *  while it is missing, and 导入 HumanSL 模型 (importHumanSlModel, java:3862-3908). */
function humanSlModelCard(): HTMLElement {
  const model = state.view?.settings.human_sl.model ?? { status: "Missing" as const, path: null };
  const installed = model.status === "Installed";
  const tag = tagged(node("span", installed ? t("AutoSetup.downloaded") : t("AutoSetup.notDownloaded")), installed ? "ready" : "missing");
  tag.dataset.key = "setup.humansl.status";
  const importButton = starts(action("setup.humansl.import", t("AutoSetup.importHumanSlModel"), () => resourceCommand({ type: "ImportHumanSlModel", path: null }, "setup.humansl.import")));
  // A download started by AI 陪练 or 棋力评估 stops here too.
  const controls = installed ? [tag, importButton]
    : [tag, taskPlace(starts(action("setup.humansl.download", t("AutoSetup.downloadOnDemand"), () => resourceCommand({ type: "Download", item: { type: "HumanSlModel" } }, "setup.humansl.download"))), "download", HUMAN_SL_MODEL), importButton];
  return modelSection("setup.humansl", t("AutoSetup.humanSlModel"), `${t("AutoSetup.humanSlModelDescription")}  ·  ${t("AutoSetup.humanSlModelRelease")}`,
    installed && model.path ? model.path : t("AutoSetup.humanSlModelMissing"), controls);
}

/** 快速曲线轻量模型 (KataGoAutoSetupDialog.renderQuickAnalysisModel, java:2589-2622): 未下载 and 按需下载
 *  while it is missing, else the 自动使用 switch. With a KataGo known to be older than 1.17 the
 *  switch cannot be turned on (one on can still be turned off), and the reason and the way to the
 *  engine packages are under the description. */
function quickModelCard(): HTMLElement {
  const quick = state.view?.settings.quick_model ?? { status: "Missing" as const, path: null, enabled: false };
  const tip = quick.status !== "Missing" && quick.path ? quick.path : t("AutoSetup.quickAnalysisModelMissing");
  const title = t("AutoSetup.quickAnalysisModel"), description = t("AutoSetup.quickAnalysisModelDescription");
  if (quick.status === "Missing") {
    const tag = tagged(node("span", t("AutoSetup.notDownloaded")), "missing"); tag.dataset.key = "setup.quick.status";
    return modelSection("setup.quick", title, description, tip, [tag, taskPlace(starts(action("setup.quick.download", t("AutoSetup.downloadOnDemand"), () => resourceCommand({ type: "Download", item: { type: "QuickModel" } }, "setup.quick.download"))), "download", QUICK_MODEL)]);
  }
  const old = quick.status === "RequiresKataGo117";
  const use = node("label", "", "setup-quick-use"), box = node("input");
  box.type = "checkbox"; box.className = "ds-switch"; box.dataset.key = "setup.quick.enabled"; box.checked = quick.enabled; box.disabled = old && !quick.enabled;
  box.onchange = async () => {
    const enabled = box.checked;
    const result = await run({ type: "SetQuickModelEnabled", enabled });
    if (!result || result.type === "Refused") { box.checked = !enabled; return; }
    setupStatus(enabled ? t("AutoSetup.quickAnalysisModelEnabledMessage") : t("AutoSetup.quickAnalysisModelDisabledMessage"));
  };
  use.classList.toggle("disabled", box.disabled);
  use.append(t("AutoSetup.quickAnalysisModelUse"), box);
  return modelSection("setup.quick", title, description, tip, [use], old ? versionNote("setup.quick.version", product("wtRequires117"), true) : undefined);
}
