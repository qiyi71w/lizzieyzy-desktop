// ConfigDialog2.java:6701-6711, 6851-6854 and the modern 棋谱加载 / 引擎与分析 / 对局与操作 / 高级 sections
// (createDisplaySection 2955-3356). Every setting row carries its ConfigSettingTargets id as
// `data-setting-target`; edits stay a draft until 保存设置. The dialog is a page list with icons
// and a search field on the left and the pages, each a grouped list under its title, on the right.
import { registerViewHandler, run, state } from "../app";
import type { AnalysisSettings, Command, DownloadSettings, MoveRect, ProxyMode } from "../contract/generated";
import { icon, type IconName } from "../design/icons";
import { formPanel, message } from "../dialogs";
import { product, registerProduct, t } from "../i18n";
import { button, footer, groupTitle, input, primaryButton, row, switchRow } from "./controls";
import { resourceCommand, resourceView } from "../setup/dialog";
import { resourceText } from "../setup/setupText";
import { buildDisplaySettings } from "../display/settingsPage";
import { buildByoyomiSoundSettings } from "../sound/byoyomiSettingsCard";
import { buildStoneSoundSettings } from "../sound/settingsCard";
import { beginPanelDraft } from "../workbench/panelDraft";
import { tagGameTypeSettings } from "../availability/settingTags";
import { buildOpeningLibrarySettings } from "../openings/settingsGroup";
import { holdAnalysis, SettingsSave, type PageSave, type Send } from "./settingsSave";
import { githubAccelerator } from "./accelerator";
import {
  fillSources,
  formatSpeed,
  formatTtfb,
  notInForce,
  refusalText,
  sourceLabel,
  sourceOf,
  speedTestEntryChoice,
  speedTestEntryMatchesDraft,
  speedTestEntryName,
  speedTestFailureText,
  speedTestPlan,
  speedTestTargetSelectValue,
} from "./downloadSource";

registerProduct({
  ZhCn: {
    settingsSearch: "搜索设置", settingsNoMatch: "没有匹配的设置",
    settingsKeptDuringFox: "以下设置没有保存，仍是原来的值：\n{0}\n\n野狐直连期间不能修改它们，请停止野狐直连后再改。",
  },
  ZhTw: {
    settingsSearch: "搜尋設定", settingsNoMatch: "沒有符合的設定",
    settingsKeptDuringFox: "以下設定沒有儲存，仍是原來的值：\n{0}\n\n野狐直連期間不能修改它們，請停止野狐直連後再改。",
  },
  EnUs: {
    settingsSearch: "Search settings", settingsNoMatch: "No matching settings",
    settingsKeptDuringFox: "These settings were not saved and keep their previous values:\n{0}\n\nThey cannot be changed during Fox direct connection. Stop Fox direct connection, then change them.",
  },
  JaJp: {
    settingsSearch: "設定を検索", settingsNoMatch: "一致する設定はありません",
    settingsKeptDuringFox: "次の設定は保存されず、元の値のままです：\n{0}\n\n野狐接続中は変更できません。野狐接続を停止してから変更してください。",
  },
  KoKr: {
    settingsSearch: "설정 검색", settingsNoMatch: "일치하는 설정이 없습니다",
    settingsKeptDuringFox: "다음 설정은 저장되지 않았으며 이전 값 그대로입니다:\n{0}\n\nFox 연결 중에는 변경할 수 없습니다. Fox 연결을 중지한 뒤 변경하세요.",
  },
  ThTh: {
    settingsSearch: "ค้นหาการตั้งค่า", settingsNoMatch: "ไม่พบการตั้งค่าที่ตรงกัน",
    settingsKeptDuringFox: "การตั้งค่าต่อไปนี้ไม่ได้บันทึกและยังคงเป็นค่าเดิม:\n{0}\n\nแก้ไขไม่ได้ขณะเชื่อมต่อ Fox โปรดหยุดการเชื่อมต่อ Fox แล้วจึงแก้ไข",
  },
});

let fieldErrors = 0;

/** 校验不通过 (DESIGN.md Dialogs) in a row of 综合设置: `show` marks the field and puts the reason
 *  on a line at the end of the row; editing any of the row's `fields` takes both away. */
function rowError(rowEl: HTMLElement, fields: HTMLElement[]): { show(field: HTMLElement, reason: string): void; clear(): void } {
  const line = document.createElement("span");
  line.className = "settings-field-error"; line.id = `settings-field-error-${++fieldErrors}`; line.setAttribute("role", "alert"); line.hidden = true;
  rowEl.append(line);
  const clear = () => {
    for (const field of fields) { field.classList.remove("invalid"); field.removeAttribute("aria-invalid"); field.removeAttribute("aria-errormessage"); }
    line.hidden = true; line.textContent = "";
  };
  for (const field of fields) field.addEventListener("input", clear);
  return {
    clear,
    show(field, reason) {
      clear();
      field.classList.add("invalid"); field.setAttribute("aria-invalid", "true"); field.setAttribute("aria-errormessage", line.id);
      line.textContent = reason; line.hidden = false;
    },
  };
}

/** 综合设置's navigation sections in Java order (ConfigDialog2 `SettingSection` plus 关于). */
export type SettingsSection = "display" | "kifu" | "engine" | "play" | "theme" | "advanced" | "about";

/** A section page built by the module that owns its settings (显示, 主题). `save` applies the
 *  page's edits with 保存设置, each command through `saving`, and is false when they were invalid
 *  or a command failed; `closed`, when given, runs once the dialog closed, however it closed. */
export interface SettingsPage {
  save: (saving: PageSave) => Promise<boolean>;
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
  return openSettings(section, onOpened);
}

/** 野狐 AI 直连 has the engine: listening or playing, or reading or restoring the engine's
 *  settings. The core then refuses the analysis pause and the settings it does not admit. */
function foxHasEngine(): boolean {
  const fox = state.view?.fox;
  return !!fox && (fox.owns_board || fox.preparing || fox.restoring);
}

/** What a control shows: a switch's state, a field's or a list's value. */
function shownValue(control: Element): string {
  if (control instanceof HTMLInputElement && (control.type === "checkbox" || control.type === "radio")) return String(control.checked);
  return (control as HTMLInputElement | HTMLSelectElement).value;
}

/** `run` as 综合设置 sends: its commands are global settings, sent like any other for the record
 *  shown now. */
const sendSetting: Send = (command, presented) => run(command, undefined, presented);

/** LizzieFrame.openConfigDialog2 (LizzieFrame.java:3032-3048): no engine analyses while the
 *  modal dialog is open, and everything goes on as before once it closes (HoldAnalysis; a game,
 *  an engine match, 自动分析 and the user's pause are left as they are). Not while 野狐 AI 直连
 *  has the engine (settingsSave.ts). A page reopening the dialog hands the hold to the new dialog
 *  (`inherited`, what takes the hold back), as Java's nested openConfigDialog2 finds analysis
 *  already paused and the outer call resumes it after both. */
async function openSettings(section: SettingsSection, onOpened?: (body: HTMLElement) => void, inherited?: () => Promise<void>): Promise<void> {
  if (!state.view) return;
  const release = inherited ?? (await holdAnalysis(foxHasEngine(), sendSetting));
  let handedOver = false;
  const settings = { ...state.view.settings.engine.analysis };
  const analysisAtOpen = JSON.stringify(settings);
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
      void openSettings(target, undefined, release);
      return true;
    },
    reopen: async (target) => {
      handedOver = true;
      await dialog.close();
      void openSettings(target, undefined, release);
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
          const visible = !(r instanceof HTMLElement && r.closest("[hidden]"));
          const match = visible && (r.textContent ?? "").toLowerCase().includes(query);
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
  // 落子声 and 读秒声 (this product's own cards) after 鼠标交互与坐标格式.
  const stoneSounds = buildStoneSoundSettings(play);
  const byoyomiSounds = buildByoyomiSoundSettings(play);
  // 开局库 (仅五子棋) closes the page.
  const openingLibraries = buildOpeningLibrarySettings(play);
  // 高级与性能 (3238-3278): Java order 对局时后台计算, 快速切换, Lizzie 缓存, 空棋盘停止计算, 首次启动智能测速,
  // 网络代理. Java's 五子棋无提子规则 is not here: Gomoku is a record of its own 棋类.
  groupTitle(advanced, t("ConfigDialog2.modern.advanced.title"), t("ConfigDialog2.modern.advanced.subtitle"));
  // chkPonder (leelaz.play-ponder, ConfigDialog2.java:1898-1901, 6674): the 修改AI用时 setting.
  const ponder = toggleRow(advanced, "config.advanced.ponder", "settings.game.playPonder", t("ConfigDialog2.modern.advanced.ponder"), t("ConfigDialog2.modern.advanced.ponderSub"), state.view.settings.game.playPonder);
  const fast = toggleRow(advanced, "config.advanced.fast-switch", "settings.analysis.fastEngineChange", t("ConfigDialog2.modern.advanced.fastSwitch"), t("ConfigDialog2.modern.advanced.fastSwitchSub"), settings.fastEngineChange);
  const cache = toggleRow(advanced, "config.advanced.cache", "settings.analysis.enableLizzieCache", t("ConfigDialog2.modern.advanced.cache"), t("ConfigDialog2.modern.advanced.cacheSub"), settings.enableLizzieCache);
  const stopEmpty = toggleRow(advanced, "config.advanced.stop-empty", "settings.analysis.stopAtEmptyBoard", t("ConfigDialog2.modern.advanced.stopEmpty"), t("ConfigDialog2.modern.advanced.stopEmptySub"), settings.stopAtEmptyBoard);
  const benchmark = toggleRow(advanced, "config.advanced.startup-benchmark", "settings.startupBenchmark", t("ConfigDialog2.modern.advanced.firstBenchmark"), t("ConfigDialog2.modern.advanced.firstBenchmarkSub"), startupBenchmark);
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
  const proxyAddress = row(advanced, t("ConfigDialog2.modern.proxy.manual"), "", ...address); proxyAddress.dataset.settingTarget = "config.proxy.manual-address";
  let refreshSpeedTest = () => {};
  const toggleManual = () => { host.disabled = port.disabled = mode.value !== "Manual"; refreshSpeedTest(); }; mode.onchange = toggleManual; toggleManual();
  host.addEventListener("input", () => refreshSpeedTest());
  port.addEventListener("input", () => refreshSpeedTest());
  const proxyError = rowError(proxyAddress, [mode, host, port]);
  // 下载源 and its custom accelerator address (downloadSource.ts), this product's own rows after
  // 网络代理: saved with 保存设置. 检查更新 on 关于 saves the same setting at once; while neither
  // row here is edited they follow it, and a draft made before it saved is refused, not written
  // over it. The address stays while another source is chosen.
  let savedDownload: DownloadSettings = resourceView()?.download ?? { source: { type: "Auto" }, customPrefix: "" };
  const sites = () => resourceView()?.downloadSites ?? [];
  const source = document.createElement("select"); source.dataset.key = "settings.download.source";
  fillSources(source, savedDownload, sites());
  const sourceRow = row(advanced, product("downloadSource"), `${product("downloadSourceSub")}\n${product("downloadSourceTiming")}`, source);
  sourceRow.dataset.settingTarget = "config.download.source";
  const sourceError = rowError(sourceRow, [source]);
  const customPrefix = input(savedDownload.customPrefix); customPrefix.dataset.key = "settings.download.githubAccelerator";
  customPrefix.placeholder = "https://"; customPrefix.spellcheck = false; customPrefix.autocomplete = "off"; customPrefix.inputMode = "url";
  const customError = rowError(row(advanced, product("downloadSourceCustom"), product("customPrefixSub"), customPrefix), [customPrefix]);
  const refuseCustom = (reason = product("customPrefixInvalid")) => { showPage("advanced"); customError.show(customPrefix, reason); customPrefix.focus(); };
  /** The address field is for 自定义 alone. Leaving 自定义 with an address the core would refuse
   *  puts back the saved one, so a disabled field never holds what 保存设置 cannot send. */
  const sourceChanged = () => {
    if (source.value !== "Custom" && githubAccelerator(customPrefix.value) === null && customPrefix.value !== savedDownload.customPrefix) {
      customPrefix.value = savedDownload.customPrefix;
    }
    if (source.value !== "Custom") customPrefix.dispatchEvent(new Event("input"));
    customPrefix.disabled = source.value !== "Custom";
    refreshSpeedTest();
  };
  source.addEventListener("change", sourceChanged);
  customPrefix.addEventListener("input", () => refreshSpeedTest());
  customPrefix.disabled = source.value !== "Custom";
  /** A saved setting that is not in force (a site this version does not offer, a custom address
   *  in another format) says so at its row; downloads then come from GitHub alone. */
  const showNotInForce = () => {
    const why = notInForce(savedDownload, sites());
    if (why && savedDownload.source.type === "Custom") customError.show(customPrefix, why);
    else if (why) sourceError.show(source, why);
  };
  showNotInForce();
  // 下载源测速: in-place bounded Release-file speed test on 高级. Shows destinations before
  // starting, honours the chosen mode, stops in place, and never saves automatically.
  const speedTestBtn = button(product("speedTestStart"), () => void toggleSpeedTest());
  speedTestBtn.dataset.key = "settings.download.speedTest";
  const speedTestRow = row(advanced, product("speedTestTitle"), " ", speedTestBtn);
  speedTestRow.dataset.settingTarget = "config.download.speed-test";
  speedTestRow.classList.add("speed-test-row");
  const speedTestSub = speedTestRow.querySelector<HTMLElement>(".ds-row-sub")!;
  const speedTestPanel = document.createElement("div");
  speedTestPanel.className = "speed-test-panel";
  speedTestPanel.hidden = true;
  const speedTestList = document.createElement("div");
  speedTestList.className = "speed-test-list";
  const speedTestFooter = document.createElement("div");
  speedTestFooter.className = "speed-test-footer";
  const speedTestStatus = document.createElement("span");
  speedTestStatus.className = "speed-test-status";
  speedTestStatus.setAttribute("role", "status");
  const keepAutoBtn = button(product("speedTestKeepAuto"), () => {
    source.value = "Auto";
    sourceChanged();
    source.dispatchEvent(new Event("input"));
  });
  keepAutoBtn.dataset.key = "settings.download.speedTest.keepAuto";
  speedTestFooter.append(speedTestStatus, keepAutoBtn);
  speedTestPanel.append(speedTestList, speedTestFooter);
  const speedTestError = rowError(speedTestRow, [speedTestBtn]);
  speedTestRow.append(speedTestPanel);
  const reportSpeedTestError = (key: string) => {
    if (body.isConnected && (key === "Network.githubAcceleratorInvalid" || key === "Network.downloadSiteUnavailable")) {
      refuseDownload(key);
      // Focusing the control alone can leave the reason below the scroller.
      const field = key === "Network.githubAcceleratorInvalid" ? customPrefix : source;
      field.closest(".ds-row")?.scrollIntoView({ block: "nearest" });
      return;
    }
    const reason = refusalText(key, t("WindowsUpdate.page.title"));
    const text = key === "AutoSetup.failed" || reason === key ? product("speedTestFailOther") : reason;
    if (!body.isConnected) { void message(product("speedTestTitle"), text, "warning"); return; }
    showPage("advanced");
    speedTestError.show(speedTestBtn, text);
    speedTestBtn.focus();
    speedTestRow.scrollIntoView({ block: "start" });
  };
  // A start reply can precede its view (even across close). Keep the assigned id until
  // the view catches up; a delayed stop must never look up a replacement run.
  let startingSpeedTest = false;
  let startedRun = 0;
  let stoppingRun = 0;
  const stopSpeedTest = async (id: number) => {
    if (stoppingRun === id) return;
    stoppingRun = id;
    const reply = await run({ type: "Resource", op: { type: "CancelDownloadSpeedTest", run: id } }, undefined, () => true);
    stoppingRun = 0;
    // Only the core's cancel result confirms this id is no longer active. The last
    // rendered view may still show Stop until the final measurements arrive.
    if (reply?.type === "Refused") reportSpeedTestError(reply.message_key);
    else if (reply?.type === "Resource" && reply.result.type === "Refused" && reply.result.message_key !== "AutoSetup.taskStale") {
      reportSpeedTestError(reply.result.message_key);
    }
  };
  const toggleSpeedTest = async () => {
    const current = resourceView()?.speedTest;
    speedTestError.clear();
    if (current?.running) {
      if (!current.cancelling) await stopSpeedTest(current.run);
      return;
    }
    if (startingSpeedTest || startedRun > (current?.run ?? 0)) return;
    const draft: DownloadSettings = { source: sourceOf(source.value), customPrefix: customPrefix.value };
    const plan = speedTestPlan(draft, sites());
    if (plan.blocked === "custom") { reportSpeedTestError("Network.githubAcceleratorInvalid"); return; }
    if (plan.blocked === "site") { reportSpeedTestError("Network.downloadSiteUnavailable"); return; }
    startingSpeedTest = true;
    const reply = await run({ type: "Resource", op: { type: "StartDownloadSpeedTest", settings: draft } }, undefined, () => true);
    startingSpeedTest = false;
    const result = reply?.type === "Resource" ? reply.result : reply;
    if (result?.type === "Refused") reportSpeedTestError(result.message_key);
    if (result?.type === "Started") {
      startedRun = result.task;
      if (!body.isConnected) await stopSpeedTest(startedRun);
    }
  };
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
  tagGameTypeSettings(scroller);
  body.append(scroller);
  showPage(section in pages ? section : "engine");
  // What every field, list and switch showed when the dialog opened; `edited` names the rows of
  // those changed since (a row's name without the 棋类 tag after it).
  const opened = new Map<Element, string>();
  for (const control of scroller.querySelectorAll("input, select")) opened.set(control, shownValue(control));
  const edited = (...controls: Element[]): string[] => {
    const changed = controls.filter((control) => opened.has(control) && opened.get(control) !== shownValue(control));
    const names = changed.map((control) => control.closest(".ds-row")?.querySelector(".ds-row-title")?.firstChild?.textContent?.trim() ?? "");
    return [...new Set(names)].filter((name) => name !== "");
  };
  /** Shows `now`, 下载源 as saved elsewhere (检查更新), in its rows, as what they opened with. */
  const adoptDownload = (now: DownloadSettings) => {
    savedDownload = now;
    fillSources(source, now, sites());
    customPrefix.value = now.customPrefix;
    for (const control of [source, customPrefix]) { control.dispatchEvent(new Event("input")); opened.set(control, shownValue(control)); }
    customPrefix.disabled = source.value !== "Custom";
    showNotInForce();
    refreshSpeedTest();
  };
  /** Downloads speed-test row projection: updates destination preview, in-place Start/Stop/Retest
   *  button, and per-source measurements without rebuilding unchanged DOM. */
  let lastSpeedTestKey = "";
  refreshSpeedTest = () => {
    const currentSites = sites();
    const st = resourceView()?.speedTest ?? null;
    const proxyDirty = edited(mode, host, port).length > 0;
    const downloadDirty = edited(source, customPrefix).length > 0;
    const renderKey = JSON.stringify([st, source.value, customPrefix.value, proxyDirty, downloadDirty, currentSites]);
    if (renderKey === lastSpeedTestKey) return;
    lastSpeedTestKey = renderKey;

    const draft: DownloadSettings = { source: sourceOf(source.value), customPrefix: customPrefix.value };
    const plan = speedTestPlan(draft, currentSites);
    const lines: string[] = [];
    if (plan.blocked === "custom") lines.push(product("speedTestPreviewCustomInvalid"));
    else if (plan.blocked === "site") lines.push(product("speedTestPreviewSiteUnavailable"));
    else if (plan.githubOnly) lines.push(product("speedTestPreviewGithubOnly"));
    else lines.push(product("speedTestPreview", plan.targets.join(" · ")));
    if (proxyDirty) lines.push(product("speedTestProxyNotice"));
    speedTestSub.textContent = lines.join("\n");

    const active = document.activeElement;
    const focusedInPanel = active instanceof HTMLElement && speedTestPanel.contains(active);
    const focusedInList = active instanceof HTMLElement && speedTestList.contains(active);
    const focusedKey = focusedInList ? active.dataset.key ?? null : null;
    const focusedKeepAuto = active === keepAutoBtn;
    const focusedBtn = active === speedTestBtn;
    // Focus fallback that always lands inside .modal-box even when search filtering hides sourceRow
    // (display: none), keeping Escape, Enter (Apply) and Tab active in dialogs.ts.
    const focusModalFallback = () => {
      const box = body.closest<HTMLElement>(".modal-box");
      for (const candidate of [source, box]) {
        if (!candidate) continue;
        if (candidate instanceof HTMLSelectElement && candidate.disabled) continue;
        if (candidate !== box && candidate.getClientRects().length === 0) continue;
        candidate.focus({ preventScroll: true });
        if (document.activeElement === candidate) return;
      }
    };

    if (st?.running) {
      speedTestBtn.textContent = st.cancelling ? product("speedTestStopping") : product("speedTestStop");
      speedTestBtn.disabled = st.cancelling;
      speedTestBtn.title = st.cancelling ? product("speedTestStopping") : "";
    } else {
      speedTestBtn.textContent = st ? product("speedTestRetest") : product("speedTestStart");
      speedTestBtn.disabled = false;
      speedTestBtn.title = "";
    }
    if (focusedBtn && speedTestBtn.disabled) focusModalFallback();

    speedTestPanel.hidden = !st;
    if (!st) {
      if (focusedInPanel) focusModalFallback();
      return;
    }

    const rows: HTMLElement[] = [];
    const head = document.createElement("div");
    head.className = "speed-test-head";
    head.setAttribute("aria-hidden", "true");
    for (const [cls, label] of [
      ["speed-test-source", product("speedTestColSource")],
      ["speed-test-ttfb", product("speedTestColTtfb")],
      ["speed-test-speed", product("speedTestColSpeed")],
      ["speed-test-action", product("speedTestColAction")],
    ]) {
      const cell = document.createElement("span");
      cell.className = cls;
      cell.textContent = label;
      head.append(cell);
    }
    rows.push(head);

    for (const entry of st.entries) {
      const targetVal = speedTestTargetSelectValue(entry.target);
      const isSelected = speedTestEntryMatchesDraft(entry, draft);
      const selectable = [...source.options].some((o) => o.value === targetVal && !o.disabled)
        && (entry.target.type !== "Custom" || githubAccelerator(entry.destination) !== null);
      const item = document.createElement("div");
      item.className = "speed-test-entry" + (isSelected ? " selected" : "");
      item.dataset.key = `settings.download.speedTest.entry.${targetVal}`;

      const srcCol = document.createElement("div");
      srcCol.className = "speed-test-source";
      const nameLine = document.createElement("div");
      nameLine.className = "speed-test-name-line";
      const name = document.createElement("span");
      name.className = "speed-test-name";
      name.textContent = speedTestEntryName(entry);
      nameLine.append(name);
      if (entry.status === "Pending" || entry.status === "Running" || entry.status === "Cancelled") {
        const stateTag = document.createElement("span");
        stateTag.className = `speed-test-state ${entry.status.toLowerCase()}`;
        stateTag.textContent = entry.status === "Running"
          ? product("speedTestRunning")
          : entry.status === "Cancelled"
            ? product("speedTestCancelled")
            : product("speedTestPending");
        nameLine.append(stateTag);
      }
      srcCol.append(nameLine);

      const dest = document.createElement("span");
      dest.className = "speed-test-dest";
      dest.textContent = entry.destination;
      srcCol.append(dest);

      if (entry.status === "Failed") {
        const fail = document.createElement("span");
        fail.className = "speed-test-fail";
        fail.textContent = speedTestFailureText(entry.failure);
        srcCol.append(fail);
      }

      const ttfb = document.createElement("span");
      ttfb.className = "speed-test-ttfb";
      ttfb.dataset.label = product("speedTestColTtfb");
      ttfb.textContent = entry.status === "Done" ? formatTtfb(entry.ttfbMs) : "—";

      const speed = document.createElement("span");
      speed.className = "speed-test-speed";
      speed.dataset.label = product("speedTestColSpeed");
      speed.textContent = entry.status === "Done" ? formatSpeed(entry.bytesPerSec) : "—";

      const actionCol = document.createElement("span");
      actionCol.className = "speed-test-action";
      const chooseBtn = button(
        isSelected ? product("speedTestSelected") : product("speedTestUse"),
        () => {
          const choice = speedTestEntryChoice(entry);
          source.value = choice.sourceValue;
          if (choice.customPrefix !== null) customPrefix.value = choice.customPrefix;
          sourceChanged();
          source.dispatchEvent(new Event("input"));
          if (choice.customPrefix !== null) customPrefix.dispatchEvent(new Event("input"));
        },
        !isSelected && selectable,
      );
      chooseBtn.dataset.key = `settings.download.speedTest.choose.${targetVal}`;
      if (isSelected) {
        chooseBtn.classList.add("speed-test-chosen");
        chooseBtn.classList.remove("unavailable");
        chooseBtn.title = "";
      }
      actionCol.append(chooseBtn);

      item.append(srcCol, ttfb, speed, actionCol);
      rows.push(item);
    }
    speedTestList.replaceChildren(...rows);

    const label = sourceLabel(source.value, currentSites);
    speedTestStatus.textContent = downloadDirty
      ? product("speedTestDraftPending", label, t("SetKataRules.btnApply"))
      : product("speedTestDraftCurrent", label);
    keepAutoBtn.hidden = source.value === "Auto";

    // Keep keyboard focus inside the modal box when rows rebuild or a clicked button hides/disables
    // itself, so Escape, Enter and Tab in dialogs.ts stay active.
    if (focusedInList) {
      const same = focusedKey
        ? speedTestList.querySelector<HTMLButtonElement>(`[data-key="${CSS.escape(focusedKey)}"]`)
        : null;
      if (same && !same.disabled && same.getClientRects().length > 0) {
        same.focus({ preventScroll: true });
        if (document.activeElement !== same) focusModalFallback();
      } else {
        focusModalFallback();
      }
    } else if (focusedKeepAuto && keepAutoBtn.hidden) {
      focusModalFallback();
    }
  };
  refreshSpeedTest();
  /** 下载源 refused by the core: a draft made before 检查更新 saved another now shows that one. */
  const refuseDownload = (key: string) => {
    if (key === "Network.githubAcceleratorInvalid") { refuseCustom(); return; }
    const now = resourceView()?.download;
    if (key === "Network.downloadSourceChanged" && now) adoptDownload(now);
    showPage("advanced"); sourceError.show(source, refusalText(key, t("WindowsUpdate.page.title"))); source.focus();
  };
  // While neither 下载源 row is edited, they follow what 检查更新 saves; speed-test view updates live.
  const stopFollowing = registerViewHandler(() => {
    const now = resourceView()?.download;
    if (now && JSON.stringify(now) !== JSON.stringify(savedDownload) && !edited(source, customPrefix).length) adoptDownload(now);
    refreshSpeedTest();
  });
  const dialog = formPanel(t("Menu.comprehensiveSettings"), body);
  /** 保存设置 (saveConfig): true once everything was applied and the dialog closed. */
  const apply = async (): Promise<boolean> => {
    const invalid = [...inputs, ...displayRows.fields].find((control) => !control.checkValidity());
    if (invalid) { showPage(Object.keys(pages).find((id) => pages[id].contains(invalid)) ?? "engine"); invalid.reportValidity(); return false; }
    const proxyMode: ProxyMode = mode.value === "System" ? "System" : mode.value === "Manual" ? "Manual" : "Direct";
    const validPort = /^\d+$/.test(port.value) && Number(port.value) >= 1 && Number(port.value) <= 65535;
    if (proxyMode === "Manual" && (!host.value.trim() || !validPort)) {
      const field = !host.value.trim() ? host : port;
      showPage("advanced");
      proxyError.show(field, t(field === host ? "ConfigDialog2.modern.proxy.hostRequired" : "ConfigDialog2.modern.proxy.invalidPort"));
      field.focus(); return false;
    }
    // What 下载源 saves, when one of its rows was edited: the address as the core keeps it (an
    // unchanged saved one as it is), checked before anything is sent.
    const downloadRows = edited(source, customPrefix);
    let download: DownloadSettings | null = null;
    if (downloadRows.length) {
      const prefix = customPrefix.value === savedDownload.customPrefix ? savedDownload.customPrefix : githubAccelerator(customPrefix.value);
      if (prefix === null || (source.value === "Custom" && !githubAccelerator(prefix))) { refuseCustom(); return false; }
      download = { source: sourceOf(source.value), customPrefix: prefix };
    }
    settings.limitTime = time.checked; settings.limitPlayout = visits.checked; settings.fastEngineChange = fast.checked;
    settings.autoCheckEngineAlive = checkAlive.checked;
    settings.enableLizzieCache = cache.checked; settings.stopAtEmptyBoard = stopEmpty.checked; settings.alwaysGtp = alwaysGtp.checked;
    const proxy = { proxyMode, proxyHost: host.value.trim(), proxyPort: validPort ? Number(port.value) : 7897 };
    const saving = new SettingsSave(foxHasEngine(), sendSetting);
    const pageSave: PageSave = { send: (command, names) => saving.send(command, names), edited };
    /** Sends a command that saves the rows of `controls`; false when it failed. */
    const send = async (command: Command, ...controls: Element[]) => (await saving.send(command, edited(...controls))) !== "failed";
    const proxyRows = edited(mode, host, port);
    if (saving.sends(proxyRows.length > 0, JSON.stringify(proxy) !== JSON.stringify(network))) {
      if (saving.fox) {
        if ((await saving.send({ type: "Resource", op: { type: "SetNetworkProxy", settings: proxy } }, proxyRows)) === "failed") {
          if (saving.refused) { showPage("advanced"); proxyError.show(host, resourceText(saving.refused)); host.focus(); }
          return false;
        }
      } else {
        const result = await resourceCommand({ type: "SetNetworkProxy", settings: proxy }); if (!result || result.type === "Refused") return false;
      }
    }
    if (download && JSON.stringify(download) !== JSON.stringify(savedDownload)) {
      const op = { type: "SetDownloadSource" as const, settings: download, expected: savedDownload };
      const sent = await saving.send({ type: "Resource", op }, downloadRows);
      if (sent === "failed") { if (saving.refused) refuseDownload(saving.refused); return false; }
    }
    if (benchmark.checked !== startupBenchmark && !(await send({ type: "Tuning", op: { type: "SetStartupBenchmark", enabled: benchmark.checked } }, benchmark))) return false;
    const nowGame = state.view?.settings ?? loading;
    if (ponder.checked !== nowGame.game.playPonder
      && !(await send({ type: "Game", op: { type: "SetAiTime", time: nowGame.game.aiTime, ponder: ponder.checked, autoplay: nowGame.autoplay.settings } }, ponder))) return false;
    // The draft's rows over the currently committed settings; untouched fields keep their values.
    const committed = state.view?.settings ?? loading;
    const nextEdit = { ...committed.edit, allowDoubleClick: doubleClick.checked, clickReview: clickReview.checked, allowDrag: drag.checked, showRightMenu: rightClick.value === "menu", moveRect: moveRect.value as MoveRect };
    if (JSON.stringify(nextEdit) !== JSON.stringify(committed.edit)
      && !(await send({ type: "SetEditSettings", settings: nextEdit }, doubleClick, clickReview, drag, rightClick, moveRect))) return false;
    const nowProblems = state.view?.settings.problems ?? problems;
    if (hideControls.checked !== nowProblems.hideControlPane
      && !(await send({ type: "SetProblemList", settings: { ...nowProblems, hideControlPane: hideControls.checked } }, hideControls))) return false;
    const now = state.view?.settings ?? loading;
    if (autoAnalyze.checked !== now.auto_quick_analyze_on_load && !(await send({ type: "SetAutoQuickAnalyze", enabled: autoAnalyze.checked }, autoAnalyze))) return false;
    if (jumpLast.checked !== now.load_sgf_last && !(await send({ type: "SetLoadSgfLast", enabled: jumpLast.checked }, jumpLast))) return false;
    if (readKomi.checked !== now.read_komi && !(await send({ type: "SetReadKomi", enabled: readKomi.checked }, readKomi))) return false;
    if (!(await displayRows.save(pageSave))) return false;
    // A refused 落子声 or 读秒声 file says why in its row.
    if (!(await stoneSounds.save(pageSave))) { showPage("play"); stoneSounds.showRefusal(); return false; }
    if (!(await byoyomiSounds.save(pageSave))) { showPage("play"); byoyomiSounds.showRefusal(); return false; }
    for (const page of registered) if (!(await page.save(pageSave))) return false;
    if (!(await panels.save(pageSave))) return false;
    // Over the committed tracking settings: the 主题 page may have just saved its outline rows.
    const nowTracking = state.view?.settings.tracking ?? loading.tracking;
    if (Number(trackingVisits.value) !== nowTracking.maxVisits
      && !(await send({ type: "SetTrackingSettings", settings: { ...nowTracking, maxVisits: Number(trackingVisits.value) } }, trackingVisits))) return false;
    if (saving.sends(JSON.stringify(settings) !== analysisAtOpen, true)
      && !(await send({ type: "SetAnalysisSettings", settings }, ...scroller.querySelectorAll('[data-key^="settings.analysis."]')))) return false;
    await dialog.close();
    // One message for everything 野狐 AI 直连 kept unsaved, once the dialog is out of its way.
    if (saving.kept.length) await message(t("Message.title"), product("settingsKeptDuringFox", saving.kept.join("\n")), "warning");
    return true;
  };
  const save = primaryButton(t("SetKataRules.btnApply"), () => void apply()); save.dataset.key = "settings.apply";
  const cancel = button(t("SetKataRules.btnCancel"), () => dialog.close()); cancel.dataset.key = "settings.cancel";
  footer(body, { primary: save, cancel });
  onOpened?.(body);
  await dialog.closed;
  stopFollowing();
  const activeSpeedTest = resourceView()?.speedTest;
  if (startedRun > (activeSpeedTest?.run ?? 0)) void stopSpeedTest(startedRun);
  else if (activeSpeedTest?.running && !activeSpeedTest.cancelling) void stopSpeedTest(activeSpeedTest.run);
  stoneSounds.closed();
  byoyomiSounds.closed();
  openingLibraries.closed();
  for (const page of registered) page.closed?.();
  if (!handedOver) await release();
}
