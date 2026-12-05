// ConfigDialog2.java:6701-6711, 6851-6854 and the modern 棋谱加载 / 引擎与分析 / 对局与操作 / 高级 sections
// (createDisplaySection 2955-3356). Every setting row carries its ConfigSettingTargets id as
// `data-setting-target`; edits stay a draft until 保存设置. The dialog is a page list with icons
// and a search field on the left and the pages, each a grouped list under its title, on the right.
import { run, state } from "../app";
import type { AnalysisSettings, Command, MoveRect, ProxyMode } from "../contract/generated";
import { icon, type IconName } from "../design/icons";
import { confirm, formPanel, message } from "../dialogs";
import { product, registerProduct, t } from "../i18n";
import { button, footer, groupTitle, input, primaryButton, row, switchRow } from "./controls";
import { resourceCommand, resourceView } from "../setup/dialog";
import { buildDisplaySettings } from "../display/settingsPage";
import { buildStoneSoundSettings } from "../sound/settingsCard";
import { beginPanelDraft } from "../workbench/panelDraft";

registerProduct({
  ZhCn: { settingsSearch: "搜索设置", settingsNoMatch: "没有匹配的设置" },
  ZhTw: { settingsSearch: "搜尋設定", settingsNoMatch: "沒有符合的設定" },
  EnUs: { settingsSearch: "Search settings", settingsNoMatch: "No matching settings" },
  JaJp: { settingsSearch: "設定を検索", settingsNoMatch: "一致する設定はありません" },
  KoKr: { settingsSearch: "설정 검색", settingsNoMatch: "일치하는 설정이 없습니다" },
  ThTh: { settingsSearch: "ค้นหาการตั้งค่า", settingsNoMatch: "ไม่พบการตั้งค่าที่ตรงกัน" },
});

/** 综合设置's navigation sections in Java order (ConfigDialog2 `SettingSection` plus 关于). */
export type SettingsSection = "display" | "kifu" | "engine" | "play" | "theme" | "advanced" | "about";

/** A section page built by the module that owns its settings (显示, 主题). `save` applies the
 *  page's edits with 保存设置 and is false when they were invalid or the core refused them;
 *  `closed`, when given, runs once the dialog closed, however it closed. */
export interface SettingsPage {
  save: () => Promise<boolean>;
  closed?: () => void;
}

/** What a page may ask of its dialog: Java's `setVisible(false); openConfigDialog2(tab)` after
 *  saveConfig (`saveAndReopen`, false when the save did not go through) or without it (`reopen`,
 *  every unsaved edit dropped). */
export interface SettingsDialog {
  saveAndReopen: (section: SettingsSection) => Promise<boolean>;
  reopen: (section: SettingsSection) => Promise<void>;
}

/** Section pages registered by their owners (显示, 主题, 关于). */
export const SETTINGS_PAGES: Partial<Record<SettingsSection, (host: HTMLElement, dialog: SettingsDialog) => SettingsPage>> = {};

/** A switch row tagged with its setting target; the switch carries the automation key. */
function toggleRow(host: ParentNode, target: string, key: string, title: string, sub: string, value: boolean): HTMLInputElement {
  const r = switchRow(host, title, sub, value); r.input.dataset.key = key; r.row.dataset.settingTarget = target;
  return r.input;
}

/** A row of one select, tagged with its setting target. */
function selectRow(host: ParentNode, target: string, title: string, sub: string, select: HTMLSelectElement): void {
  row(host, title, sub, select).dataset.settingTarget = target;
}

/** The pages in navigation order with their icons. */
const NAV: [SettingsSection, () => string, IconName][] = [
  ["display", () => t("ConfigDialog2.modern.nav.display"), "nav-display"], ["kifu", () => t("ConfigDialog2.modern.nav.kifu"), "nav-kifu"],
  ["engine", () => t("ConfigDialog2.modern.nav.engine"), "nav-engine"], ["play", () => t("ConfigDialog2.modern.nav.play"), "nav-play"],
  ["theme", () => t("ConfigDialog2.modern.nav.theme"), "nav-theme"], ["advanced", () => t("ConfigDialog2.modern.nav.advanced"), "nav-advanced"],
  ["about", () => t("ConfigDialog2.modern.nav.about"), "nav-about"],
];

/** `onOpened` runs once the dialog and its 保存设置 / 取消 controls are in place, before the
 *  dialog closes; it may locate rows but must not change the draft. */
export function openAnalysisSettings(section: SettingsSection = "engine", onOpened?: (body: HTMLElement) => void): Promise<void> {
  return openSettings(section, onOpened, false);
}

/** LizzieFrame.openConfigDialog2 (LizzieFrame.java:3032-3048): no engine analyses while the
 *  modal dialog is open, and everything goes on as before once it closes (HoldAnalysis; a game,
 *  an engine match, 自动分析 and the user's pause are left as they are). A page reopening the
 *  dialog hands the hold to the new dialog (`inherited`), as Java's nested openConfigDialog2
 *  finds analysis already paused and the outer call resumes it after both. */
async function openSettings(section: SettingsSection, onOpened: ((body: HTMLElement) => void) | undefined, inherited: boolean): Promise<void> {
  if (!state.view) return;
  if (!inherited) await run({ type: "HoldAnalysis", held: true });
  let handedOver = false;
  const settings = { ...state.view.settings.engine.analysis };
  const network = { ...(resourceView()?.network ?? { proxyMode: "Direct" as const, proxyHost: "127.0.0.1", proxyPort: 7897 }) };
  const startupBenchmark = state.view.settings.engine.startup_benchmark;
  const body = document.createElement("div"); body.className = "engine-settings";
  const nav = document.createElement("nav");
  // One scroller for the pages: a page at a time, or every page while the search filters.
  const scroller = document.createElement("div"); scroller.className = "settings-pages";
  const form = document.createElement("div"); form.className = "engine-settings-form";
  const advanced = document.createElement("div"); advanced.className = "engine-settings-form"; advanced.hidden = true;
  const play = document.createElement("div"); play.className = "engine-settings-form"; play.hidden = true;
  const kifu = document.createElement("div"); kifu.className = "engine-settings-form"; kifu.hidden = true;
  const pages = { engine: form, advanced, play, kifu } as Record<string, HTMLElement>;
  const panels = beginPanelDraft();
  const registered: SettingsPage[] = [];
  const owner: SettingsDialog = {
    saveAndReopen: async (target) => {
      handedOver = true;
      if (!(await apply())) { handedOver = false; return false; }
      void openSettings(target, undefined, true);
      return true;
    },
    reopen: async (target) => {
      handedOver = true;
      await dialog.close();
      void openSettings(target, undefined, true);
    },
  };
  for (const [key, build] of Object.entries(SETTINGS_PAGES)) {
    const page = document.createElement("div"); page.className = "engine-settings-form"; page.hidden = true;
    pages[key] = page; registered.push(build(page, owner));
  }
  // The navigation item of the shown page carries aria-current, which draws it selected; while a
  // search shows rows of every page no item does.
  const navItems = new Map<string, HTMLButtonElement>();
  let shown = section;
  const showShown = () => {
    for (const [id, page] of Object.entries(pages)) page.hidden = id !== shown;
    for (const [id, item] of navItems) if (id === shown) item.setAttribute("aria-current", "page"); else item.removeAttribute("aria-current");
  };
  const showPage = (key: string) => {
    if (search.value) { search.value = ""; filter(); }
    shown = key as SettingsSection;
    showShown();
    scroller.scrollTop = 0;
  };
  // 搜索设置: every page's rows whose name or description holds the text, under their group and
  // page titles; other parts of the pages are left out until the field is empty again.
  const search = input(""); search.type = "search"; search.placeholder = product("settingsSearch"); search.dataset.key = "settings.search";
  search.setAttribute("aria-label", product("settingsSearch"));
  const searchBox = document.createElement("label"); searchBox.className = "settings-search"; searchBox.append(icon("search"), search);
  const noMatch = document.createElement("p"); noMatch.className = "settings-no-match"; noMatch.textContent = product("settingsNoMatch"); noMatch.hidden = true;
  const filter = () => {
    const query = search.value.trim().toLowerCase();
    body.classList.toggle("filtering", query !== "");
    for (const el of body.querySelectorAll(".filtered-out")) el.classList.remove("filtered-out");
    if (!query) {
      noMatch.hidden = true;
      showShown();
      return;
    }
    let any = false;
    for (const page of Object.values(pages)) {
      page.hidden = false;
      let pageHit = false;
      let title: Element | null = null;
      let titleHit = false;
      const closeGroup = () => title?.classList.toggle("filtered-out", !titleHit);
      for (const child of [...page.children]) {
        if (child.classList.contains("settings-page-title")) continue;
        if (child.classList.contains("ds-group-title")) { closeGroup(); title = child; titleHit = false; continue; }
        const rows = child.classList.contains("ds-row") ? [child] : [...child.querySelectorAll(".ds-row")];
        let hit = false;
        for (const r of rows) {
          const match = (r.textContent ?? "").toLowerCase().includes(query);
          r.classList.toggle("filtered-out", !match);
          hit ||= match;
        }
        child.classList.toggle("filtered-out", !hit);
        titleHit ||= hit; pageHit ||= hit;
      }
      closeGroup();
      page.classList.toggle("filtered-out", !pageHit);
      any ||= pageHit;
    }
    noMatch.hidden = any;
    for (const item of navItems.values()) item.removeAttribute("aria-current");
    scroller.scrollTop = 0;
  };
  search.oninput = filter;
  // The search field heads the page list; a narrow dialog lays it across the top and keeps only
  // the items' icons, each named by its title (engine.css).
  const find = document.createElement("div"); find.className = "settings-find"; find.append(searchBox);
  for (const [key, text, glyph] of NAV) {
    const item = document.createElement("button"); item.dataset.key = `settings.nav.${key}`;
    const label = document.createElement("span"); label.className = "settings-nav-label"; label.textContent = text();
    item.append(icon(glyph), label); item.title = text();
    item.onclick = () => showPage(key);
    nav.append(item); navItems.set(key, item);
  }
  body.append(find, nav);
  // Numeric analysis fields (addInputRow / addToggleInputRow): checked with 保存设置. A limit is a
  // switch row: its value, then the switch that ends the row as every switch does; locating the
  // row reaches both.
  const inputs: HTMLInputElement[] = [];
  const inputRow = (host: ParentNode, target: string, title: string, sub: string, unit: string, control: HTMLInputElement) => {
    row(host, title, sub, control, unit).dataset.settingTarget = target;
    inputs.push(control);
  };
  const numberField = (key: keyof AnalysisSettings, title: string, sub: string) => {
    const control = input(settings[key] as number, "number"); control.dataset.key = `settings.analysis.${key}`; control.min = "0"; control.step = "1"; control.required = true;
    control.title = sub; control.setAttribute("aria-label", title);
    control.oninput = () => { Object.assign(settings, { [key]: Number(control.value) }); };
    return control;
  };
  const numberRow = (host: ParentNode, target: string, key: keyof AnalysisSettings, title: string, sub: string, unit: string) => {
    inputRow(host, target, title, sub, unit, numberField(key, title, sub));
  };
  /** A limit's row; the switch carries `switchKey` and enables the value (ConfigDialog2.java:1777-1794).
   *  Switching it off with a value the field refuses puts back the saved value, so a disabled field,
   *  which 保存设置 no longer checks, never sends one. */
  const limitRow = (host: ParentNode, target: string, key: keyof AnalysisSettings, switchKey: string, title: string, sub: string, unit: string, checked: boolean) => {
    const control = numberField(key, title, sub);
    const saved = String(settings[key]);
    const r = switchRow(host, title, sub, checked, control, unit);
    r.row.dataset.settingTarget = target; r.input.dataset.key = switchKey;
    control.disabled = !checked;
    r.input.onchange = () => {
      if (!r.input.checked && !control.checkValidity()) { control.value = saved; control.dispatchEvent(new Event("input")); }
      control.disabled = !r.input.checked;
    };
    inputs.push(control);
    return r.input;
  };
  // 分析与胜率曲线 after its display toggles (ConfigDialog2.java:3041-3061), then 实况分析限制 (3063-3086).
  const analysisRows = document.createDocumentFragment();
  // 选点评估计算量 (3041-3047): a 选点重点研究 setting, saved with SetTrackingSettings.
  const trackingVisits = input(state.view.settings.tracking.maxVisits, "number"); trackingVisits.dataset.key = "settings.tracking.maxVisits"; trackingVisits.min = "0"; trackingVisits.step = "1"; trackingVisits.required = true;
  trackingVisits.title = t("ConfigDialog2.modern.analysis.trackingVisitsSub"); trackingVisits.setAttribute("aria-label", t("ConfigDialog2.modern.analysis.trackingVisits"));
  inputRow(analysisRows, "config.analysis.tracking-visits", t("ConfigDialog2.modern.analysis.trackingVisits"), t("ConfigDialog2.modern.analysis.trackingVisitsSub"), t("ConfigDialog2.modern.unit.visits"), trackingVisits);
  numberRow(analysisRows, "config.analysis.suggestion-limit", "limitMaxSuggestion", t("ConfigDialog2.modern.analysis.suggestionLimit"), t("ConfigDialog2.modern.analysis.suggestionLimitSub"), t("ConfigDialog2.modern.unit.items"));
  numberRow(analysisRows, "config.analysis.variation-limit", "limitBranchLength", t("ConfigDialog2.modern.analysis.variationLimit"), t("ConfigDialog2.modern.analysis.variationLimitSub"), t("ConfigDialog2.modern.unit.moves"));
  groupTitle(analysisRows, t("ConfigDialog2.modern.analysis.liveLimits"), t("ConfigDialog2.modern.analysis.liveLimitsSub"));
  const time = limitRow(analysisRows, "config.analysis.limit-time", "maxAnalyzeTimeSeconds", "settings.analysis.limitTime", t("ConfigDialog2.modern.analysis.limitTime"), t("ConfigDialog2.modern.analysis.limitTimeSub"), t("ConfigDialog2.modern.unit.seconds"), settings.limitTime);
  const visits = limitRow(analysisRows, "config.analysis.limit-visits", "limitPlayouts", "settings.analysis.limitPlayout", t("ConfigDialog2.modern.analysis.limitVisits"), t("ConfigDialog2.modern.analysis.limitVisitsSub"), t("ConfigDialog2.modern.unit.visits"), settings.limitPlayout);
  // 对局与操作 (3162-3203) and 鼠标交互与坐标格式 > 落子矩形, 右键行为 (3205-3220, 1194-1221, 1430-1496,
  // 6650-6690, 6819-6826).
  const edit = state.view.settings.edit;
  const problems = state.view.settings.problems;
  const playRows = document.createDocumentFragment();
  const doubleClick = toggleRow(playRows, "config.play.double-click", "settings.edit.allowDoubleClick", t("ConfigDialog2.modern.play.doubleClick"), t("ConfigDialog2.modern.play.doubleClickSub"), edit.allowDoubleClick);
  const clickReview = toggleRow(playRows, "config.play.click-review", "settings.edit.clickReview", t("ConfigDialog2.modern.play.clickReview"), t("ConfigDialog2.modern.play.clickReviewSub"), edit.clickReview);
  const drag = toggleRow(playRows, "config.play.drag-stone", "settings.edit.allowDrag", t("ConfigDialog2.modern.play.drag"), t("ConfigDialog2.modern.play.dragSub"), edit.allowDrag);
  // chkShowComment is disabled while the format hides the panel (ConfigDialog2.java:4270-4283).
  panels.row(playRows, "comment", "config.play.comment-panel", t("ConfigDialog2.modern.play.commentPanel"), t("ConfigDialog2.modern.play.commentPanelSub"), state.view.settings.comment_panel_auto_hidden);
  // Checked hides the control bar (chkHideCommentControlPane -> hide-blunder-table-control-pane).
  const hideControls = toggleRow(playRows, "config.play.hide-panel-controls", "settings.problems.hideControlPane", t("ConfigDialog2.modern.play.hidePanelControls"), t("ConfigDialog2.modern.play.hidePanelControlsSub"), problems.hideControlPane);
  const interaction = document.createDocumentFragment();
  // comboFromRadios(rdoShowMoveRect, rdoShowMoveRectOnPlay, rdoNoShowMoveRect).
  const moveRect = document.createElement("select"); moveRect.dataset.key = "settings.edit.moveRect"; moveRect.title = t("ConfigDialog2.modern.interaction.moveRectSub");
  for (const [value, text] of [["Always", t("LizzieConfig.rdoShowMoveRect")], ["OnPlay", t("LizzieConfig.rdoShowMoveRectOnPlay")], ["Never", t("LizzieConfig.rdoNoShowMoveRect")]]) {
    const option = document.createElement("option"); option.value = value; option.textContent = text; moveRect.append(option);
  }
  moveRect.value = edit.moveRect;
  selectRow(interaction, "config.interaction.move-rectangle", t("ConfigDialog2.modern.interaction.moveRect"), moveRect.title, moveRect);
  const rightClick = document.createElement("select"); rightClick.dataset.key = "settings.edit.showRightMenu"; rightClick.title = t("ConfigDialog2.modern.interaction.rightClickSub");
  for (const [value, text] of [["menu", t("LizzieConfig.rdoRightClickMenu")], ["back", t("LizzieConfig.rdoRightClickBack")]]) {
    const option = document.createElement("option"); option.value = value; option.textContent = text; rightClick.append(option);
  }
  rightClick.value = edit.showRightMenu ? "menu" : "back";
  selectRow(interaction, "config.interaction.right-click", t("ConfigDialog2.modern.interaction.rightClick"), rightClick.title, rightClick);
  const displayRows = buildDisplaySettings(form, play, { analysis: analysisRows, play: playRows, interaction });
  // 落子声 (this product's own card) after 鼠标交互与坐标格式.
  const stoneSounds = buildStoneSoundSettings(play);
  // 高级与性能 (3238-3278): Java order 对局时后台计算, 快速切换, Lizzie 缓存, 空棋盘停止计算, 首次启动智能测速,
  // 五子棋无提子规则, 网络代理.
  groupTitle(advanced, t("ConfigDialog2.modern.advanced.title"), t("ConfigDialog2.modern.advanced.subtitle"));
  // chkPonder (leelaz.play-ponder, ConfigDialog2.java:1898-1901, 6674): the 修改AI用时 setting.
  const ponder = toggleRow(advanced, "config.advanced.ponder", "settings.game.playPonder", t("ConfigDialog2.modern.advanced.ponder"), t("ConfigDialog2.modern.advanced.ponderSub"), state.view.settings.game.playPonder);
  const fast = toggleRow(advanced, "config.advanced.fast-switch", "settings.analysis.fastEngineChange", t("ConfigDialog2.modern.advanced.fastSwitch"), t("ConfigDialog2.modern.advanced.fastSwitchSub"), settings.fastEngineChange);
  const cache = toggleRow(advanced, "config.advanced.cache", "settings.analysis.enableLizzieCache", t("ConfigDialog2.modern.advanced.cache"), t("ConfigDialog2.modern.advanced.cacheSub"), settings.enableLizzieCache);
  const stopEmpty = toggleRow(advanced, "config.advanced.stop-empty", "settings.analysis.stopAtEmptyBoard", t("ConfigDialog2.modern.advanced.stopEmpty"), t("ConfigDialog2.modern.advanced.stopEmptySub"), settings.stopAtEmptyBoard);
  const benchmark = toggleRow(advanced, "config.advanced.startup-benchmark", "settings.startupBenchmark", t("ConfigDialog2.modern.advanced.firstBenchmark"), t("ConfigDialog2.modern.advanced.firstBenchmarkSub"), startupBenchmark);
  // ConfigDialog2 高级与性能 (3271-3276): turning 五子棋无提子规则 on asks first; Cancel unchecks it.
  const noCapture = toggleRow(advanced, "config.advanced.no-capture", "settings.noCapture", t("ConfigDialog2.modern.advanced.noCapture"), t("ConfigDialog2.modern.advanced.noCaptureSub"), edit.noCapture);
  noCapture.onchange = async () => {
    if (noCapture.checked && !(await confirm(t("ConfigDialog2.chkNoCapture.title"), t("ConfigDialog2.chkNoCapture.content"), "info"))) noCapture.checked = false;
  };
  // 棋谱加载 > 打开 SGF 后行为 (ConfigDialog2.java:2956-2987): applied with 保存设置 (6641-6644).
  groupTitle(kifu, t("ConfigDialog2.modern.kifu.title"), t("ConfigDialog2.modern.kifu.subtitle"));
  const kifuRow = (target: string, field: string, title: string, sub: string, value: boolean) => toggleRow(kifu, target, `settings.kifu.${field}`, title, sub, value);
  const loading = state.view.settings;
  const autoAnalyze = kifuRow("config.kifu.auto-analyze", "auto_quick_analyze_on_load", t("ConfigDialog2.modern.kifu.autoAnalyze"), t("ConfigDialog2.modern.kifu.autoAnalyzeSub"), loading.auto_quick_analyze_on_load);
  const jumpLast = kifuRow("config.kifu.jump-last", "load_sgf_last", t("ConfigDialog2.modern.kifu.jumpLast"), t("ConfigDialog2.modern.kifu.jumpLastSub"), loading.load_sgf_last);
  const readKomi = kifuRow("config.kifu.read-komi", "read_komi", t("ConfigDialog2.modern.kifu.readKomi"), t("ConfigDialog2.modern.kifu.readKomiSub"), loading.read_komi);
  // 网络代理 (addNetworkProxyRows 3503-3534): rows of the 高级与性能 card; the address row has no description.
  const mode = document.createElement("select"); mode.dataset.key = "settings.proxy.mode";
  for (const [value, text] of [["Direct", t("ConfigDialog2.modern.proxy.direct")], ["System", t("ConfigDialog2.modern.proxy.system")], ["Manual", t("ConfigDialog2.modern.proxy.manualMode")]] as const) {
    const option = document.createElement("option"); option.value = value; option.textContent = text; mode.append(option);
  }
  mode.value = network.proxyMode;
  selectRow(advanced, "config.proxy.mode", t("ConfigDialog2.modern.proxy.title"), `${t("ConfigDialog2.modern.proxy.subtitle")}\n${t("ConfigDialog2.modern.proxy.restartHint")}`, mode);
  const host = input(network.proxyHost || "127.0.0.1"); host.dataset.key = "settings.proxy.host";
  const port = input(network.proxyPort || 7897, "number"); port.dataset.key = "settings.proxy.port"; port.min = "1"; port.max = "65535"; port.step = "1";
  // 代理主机 and 代理端口 side by side at the row's end, each with its own label.
  const address = [[t("ConfigDialog2.modern.proxy.host"), host], [t("ConfigDialog2.modern.proxy.port"), port]].map(([text, control]) => {
    const label = document.createElement("label"); label.className = "settings-proxy-part"; label.append(text, control); return label;
  });
  row(advanced, t("ConfigDialog2.modern.proxy.manual"), "", ...address).dataset.settingTarget = "config.proxy.manual-address";
  const toggleManual = () => { host.disabled = port.disabled = mode.value !== "Manual"; }; mode.onchange = toggleManual; toggleManual();
  // 日志与分析刷新 (3279-3310): 控制台隐藏时仍记录 GTP, 自动检测引擎是否存活 and the two refresh intervals.
  groupTitle(advanced, t("ConfigDialog2.modern.engineHealth.title"), t("ConfigDialog2.modern.engineHealth.subtitle"));
  const alwaysGtp = toggleRow(advanced, "config.engine.always-gtp", "settings.analysis.alwaysGtp", t("ConfigDialog2.modern.engineHealth.alwaysGtp"), t("ConfigDialog2.modern.engineHealth.alwaysGtpSub"), settings.alwaysGtp);
  const checkAlive = toggleRow(advanced, "config.engine.check-alive", "settings.analysis.autoCheckEngineAlive", t("ConfigDialog2.modern.engineHealth.checkAlive"), t("ConfigDialog2.modern.engineHealth.checkAliveSub"), settings.autoCheckEngineAlive);
  numberRow(advanced, "config.engine.update-interval", "intervalCentisec", t("ConfigDialog2.modern.engineHealth.interval"), t("ConfigDialog2.modern.engineHealth.intervalSub"), t("LizzieConfig.title.centisecond"));
  numberRow(advanced, "config.engine.ssh-update-interval", "intervalCentisecSsh", t("ConfigDialog2.modern.engineHealth.intervalSsh"), t("ConfigDialog2.modern.engineHealth.intervalSshSub"), t("LizzieConfig.title.centisecond"));
  // Each page starts with its title, the navigation item's text.
  for (const [key, text] of NAV) {
    const title = document.createElement("h2"); title.className = "settings-page-title"; title.textContent = text();
    pages[key]?.prepend(title);
  }
  scroller.append(noMatch, ...Object.values(pages));
  body.append(scroller);
  showPage(section in pages ? section : "engine");
  const dialog = formPanel(t("Menu.comprehensiveSettings"), body);
  /** 保存设置 (saveConfig): true once everything was applied and the dialog closed. */
  const apply = async (): Promise<boolean> => {
    const invalid = [...inputs, ...displayRows.fields].find((control) => !control.checkValidity());
    if (invalid) { showPage(Object.keys(pages).find((id) => pages[id].contains(invalid)) ?? "engine"); invalid.reportValidity(); return false; }
    const proxyMode: ProxyMode = mode.value === "System" ? "System" : mode.value === "Manual" ? "Manual" : "Direct";
    const validPort = /^\d+$/.test(port.value) && Number(port.value) >= 1 && Number(port.value) <= 65535;
    if (proxyMode === "Manual" && (!host.value.trim() || !validPort)) {
      showPage("advanced");
      await message(t("ConfigDialog2.modern.proxy.title"), !host.value.trim() ? t("ConfigDialog2.modern.proxy.hostRequired") : t("ConfigDialog2.modern.proxy.invalidPort"), "warning");
      (!host.value.trim() ? host : port).focus(); return false;
    }
    settings.limitTime = time.checked; settings.limitPlayout = visits.checked; settings.fastEngineChange = fast.checked;
    settings.autoCheckEngineAlive = checkAlive.checked;
    settings.enableLizzieCache = cache.checked; settings.stopAtEmptyBoard = stopEmpty.checked; settings.alwaysGtp = alwaysGtp.checked;
    const proxy = { proxyMode, proxyHost: host.value.trim(), proxyPort: validPort ? Number(port.value) : 7897 };
    if (JSON.stringify(proxy) !== JSON.stringify(network)) {
      const result = await resourceCommand({ type: "SetNetworkProxy", settings: proxy }); if (!result || result.type === "Refused") return false;
    }
    if (benchmark.checked !== startupBenchmark) {
      const result = await run({ type: "Tuning", op: { type: "SetStartupBenchmark", enabled: benchmark.checked } }); if (!result || result.type === "Refused") return false;
    }
    const nowGame = state.view?.settings ?? loading;
    if (ponder.checked !== nowGame.game.playPonder) {
      const result = await run({ type: "Game", op: { type: "SetAiTime", time: nowGame.game.aiTime, ponder: ponder.checked, autoplay: nowGame.autoplay.settings } });
      if (!result || result.type === "Refused") return false;
    }
    // The draft's rows over the currently committed settings; untouched fields keep their values.
    const committed = state.view?.settings ?? loading;
    const nextEdit = { ...committed.edit, noCapture: noCapture.checked, allowDoubleClick: doubleClick.checked, clickReview: clickReview.checked, allowDrag: drag.checked, showRightMenu: rightClick.value === "menu", moveRect: moveRect.value as MoveRect };
    if (JSON.stringify(nextEdit) !== JSON.stringify(committed.edit)) {
      const result = await run({ type: "SetEditSettings", settings: nextEdit }); if (!result || result.type === "Refused") return false;
    }
    const nowProblems = state.view?.settings.problems ?? problems;
    if (hideControls.checked !== nowProblems.hideControlPane) {
      const result = await run({ type: "SetProblemList", settings: { ...nowProblems, hideControlPane: hideControls.checked } }); if (!result || result.type === "Refused") return false;
    }
    const now = state.view?.settings ?? loading;
    const kifuChanges: [boolean, Command][] = [
      [autoAnalyze.checked !== now.auto_quick_analyze_on_load, { type: "SetAutoQuickAnalyze", enabled: autoAnalyze.checked }],
      [jumpLast.checked !== now.load_sgf_last, { type: "SetLoadSgfLast", enabled: jumpLast.checked }],
      [readKomi.checked !== now.read_komi, { type: "SetReadKomi", enabled: readKomi.checked }],
    ];
    for (const [changed, command] of kifuChanges) {
      if (!changed) continue;
      const result = await run(command); if (!result || result.type === "Refused") return false;
    }
    if (!(await displayRows.save())) return false;
    // A refused 落子声 file says why in its row.
    if (!(await stoneSounds.save())) { showPage("play"); stoneSounds.showRefusal(); return false; }
    for (const page of registered) if (!(await page.save())) return false;
    if (!(await panels.save())) return false;
    // Over the committed tracking settings: the 主题 page may have just saved its outline rows.
    const nowTracking = state.view?.settings.tracking ?? loading.tracking;
    if (Number(trackingVisits.value) !== nowTracking.maxVisits) {
      const result = await run({ type: "SetTrackingSettings", settings: { ...nowTracking, maxVisits: Number(trackingVisits.value) } }); if (!result || result.type === "Refused") return false;
    }
    const result = await run({ type: "SetAnalysisSettings", settings });
    if (!result || result.type === "Refused") return false;
    await dialog.close();
    return true;
  };
  const save = primaryButton(t("SetKataRules.btnApply"), () => void apply()); save.dataset.key = "settings.apply";
  const cancel = button(t("SetKataRules.btnCancel"), () => dialog.close()); cancel.dataset.key = "settings.cancel";
  footer(body, { primary: save, cancel });
  onOpened?.(body);
  await dialog.closed;
  stoneSounds.closed();
  for (const page of registered) page.closed?.();
  if (!handedOver) await run({ type: "HoldAnalysis", held: false });
}
