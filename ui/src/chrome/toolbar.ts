// Java double-menu top toolbar (Menu.doubleMenu / TopHeaderPanel) with the groups 自定义内容
// chooses (chrome/topGroups.ts; Menu.java:8251-9931). Items this client implements run their
// catalog command; the others keep their Java look and report that the capability is not
// available yet.
import { registerViewHandler, run, shownRecord, state, unavailable } from "../app";
import { COMMANDS, reasonText } from "../commands";
import { gameTypeReason } from "../availability";
import { rankMarkLit, setCandidateSide } from "../display/commands";
import { boardUi, onBoardUiChange } from "../display/state";
import { choosePlacement, placementLit } from "../editing/commands";
import { editing, markupToolsShown, onEditingChange } from "../editing/state";
import { product, t } from "../i18n";
import { javaDouble, parseJavaDouble } from "../workbench/paint";
import { NEW_RECORD_MENU, type MenuNode } from "./javaMenus";
import { menuOpen, openPopupMenu } from "./menubar";
import { TOOLBAR_ITEM, toolbarKeys } from "./bottombar";
import { FLASH_MENU } from "../quick/flash";
import { functionSearchRefused, openFunctionSearch } from "../search/controller";
import { limitPopup } from "../analysis/region";
import { clockText } from "../game/commands";
import { matchActive, matchPlaying } from "../match/state";
import { openMatchParameters, parametersGame, refreshParametersButton } from "../match/parameters";
import { foxOwnsEngine, submitFoxPda } from "../fox/dialog";
import type { AnalysisSettings, KataParam, Stone } from "../contract/generated";
import { PendingChanges, taken } from "./analysisDraft";
import { kataGoPda, kataRevealed, kataToolbarState, kataToolbarUse, kataValueInvalid, openEngineParameters, pdaSide, pdaSideEngine, pdaSideShown } from "../engine/kataParams";
import { openCustomPda } from "../engine/customPda";
import "../editing/chrome.css";
import "../strength/commands";
import { topGroupShown, topToolbarWraps, type TopGroup } from "./topGroups";
import { toggleDoubleMenu } from "../workbench/panels";
import "../display/painting";
import { icon, type IconName } from "../design/icons";
import { stepper } from "../design/stepper";
import { buildAiCoachButton } from "../humansl/commands";
import { buildCommentaryButton } from "../commentary/commands";
import { onlineKifuTarget } from "../online/kifuEntry";
import { drawBiasField, drawBiasText, drawLeanMark, gomokuRecord } from "../editing/gomoku";

const updaters: (() => void)[] = [];

/** A toggle button: while its choice is selected the host carries `on` and aria-pressed. */
function liveIcon(name: IconName, tip: string, selected: () => boolean, action: () => void, cls = ""): HTMLElement {
  const b = document.createElement("span");
  b.className = `tb-icon ${cls}`;
  b.title = tip;
  b.setAttribute("role", "button");
  b.setAttribute("aria-label", tip);
  b.append(icon(name));
  b.onclick = action;
  updaters.push(() => {
    const lit = selected();
    b.classList.toggle("on", lit);
    b.setAttribute("aria-pressed", String(lit));
  });
  return b;
}

/** A catalog toggle shown as a toggle button. */
function commandIcon(name: IconName, tip: string, command: string, cls = ""): HTMLElement {
  const entry = COMMANDS[command];
  const b = liveIcon(name, tip, () => entry.checked?.() ?? false, entry.run, cls);
  b.dataset.key = command;
  return b;
}

/** Marks the control function search locates for a Java top-toolbar action id
 *  (Menu.topFunctionTarget / AutoAnalyzeMenu.ACTION_PROPERTY). */
function at(id: string, control: HTMLElement): HTMLElement {
  control.dataset.function = id;
  return control;
}

/** btnMarkup and, while show-markup-tools is on, the markup buttons and 自由涂鸦 after it in Java's
 *  rightArea order (Menu.java:8694-8703; the circle button is created but never added). */
function markupTools(): HTMLElement[] {
  const tools = document.createElement("span");
  tools.className = "tb-markup";
  tools.append(
    at("toolbar.markup-letter", commandIcon("markup-letter", t("Accessibility.markupLetter"), "toolbar.markup-letter")),
    at("toolbar.markup-number", commandIcon("markup-number", t("Accessibility.markupNumber"), "toolbar.markup-number")),
    at("toolbar.markup-cross", commandIcon("markup-cross", t("Accessibility.markupCross"), "toolbar.markup-cross")),
    at("toolbar.markup-square", commandIcon("markup-square", t("Accessibility.markupSquare"), "toolbar.markup-square")),
    at("toolbar.markup-triangle", commandIcon("markup-triangle", t("Accessibility.markupTriangle"), "toolbar.markup-triangle")),
    at("toolbar.markup-eraser", commandIcon("eraser", t("Accessibility.markupEraser"), "toolbar.markup-eraser")),
    at("toolbar.markup-clear", iconButton("clear", t("Menu.btnMarkupClear.toolTipText"), "toolbar.markup-clear")),
    at("toolbar.painting", iconButton("paint-brush", t("Menu.drawPainting.toolTipText"), "toolbar.painting")),
  );
  updaters.push(() => {
    const display = markupToolsShown() ? "" : "none";
    if (tools.style.display !== display) tools.style.display = display;
  });
  return [at("toolbar.markup-tools", commandIcon("markup", t("Menu.btnMarkup.toolTipText"), "toolbar.markup-tools")), tools];
}

/** Edit bar (Menu.java:7552-7643): 添加黑子 / 添加白子 toggle back to alternate play when chosen
 *  again; 交替落子 toggles only its own icon. Each clears insert mode. */
function editBar(): HTMLElement[] {
  return [
    liveIcon("stone-black", t("Menu.playBlackToolTipText"), () => editing.placement === "Black",
      () => choosePlacement(editing.placement === "Black" ? "alternate" : "Black", false)),
    liveIcon("stone-white", t("Menu.playWhiteToolTipText"), () => editing.placement === "White",
      () => choosePlacement(editing.placement === "White" ? "alternate" : "White", false)),
    liveIcon("stone-alternate", t("Menu.playAlternatelyToolTipText"), alternateLit,
      () => choosePlacement("alternate", !alternateLit())),
    iconButton("pass", t("Menu.playPassToolTipText"), "menu.playPassMove", "tb-cut"),
  ];
}

function alternateLit(): boolean {
  return editing.placement === "alternate" && placementLit.alternate;
}

function refreshButtons(): void {
  updaters.forEach((u) => u());
}
onEditingChange(refreshButtons);
onBoardUiChange(refreshButtons);

/** rankMarkPopup (addRankMarkMenu with a popup, Menu.java:9354-9360): the count is typed into its
 *  item on every platform. */
const RANK_POPUP: MenuNode[] = [
  { t: "check", key: "Menu.rankMenu.rankNoneMove" },
  { t: "check", key: "Menu.rankMenu.rankLastMove" },
  { t: "check", key: "Menu.rankMenu.lblCustomMove" },
  { t: "check", key: "Menu.rankMenu.rankAllMove" },
  { t: "sep" },
  {
    t: "submenu",
    key: "Menu.rankMenu.evaluationMode",
    items: [
      { t: "radio", key: "Menu.rankMenu.evaluationMode.auto" },
      { t: "radio", key: "Menu.rankMenu.evaluationMode.score" },
      { t: "radio", key: "Menu.rankMenu.evaluationMode.winrate" },
      { t: "sep" },
      { t: "radio", key: "Menu.rankMenu.evaluationMode.combined" },
    ],
  },
];

/** btnRankMark: lit while move rank marks are shown (Menu.setBtnRankMark); opens rankMarkPopup below it. */
function rankMarkButton(): HTMLElement {
  const b = liveIcon("move-rank", t("Menu.btnRankMark.toolTipText"), rankMarkLit, () => openPopupMenu(b, RANK_POPUP));
  b.dataset.key = "toolbar.rank-mark";
  return b;
}

/** btnFlashAnalyze: opens FlashAnalyzeMenu below it (Menu.java:8406-8415). */
function flashButton(): HTMLElement {
  const b = iconButton("flash", t("Menu.btnAnalyze.btnFlashAnalyze"));
  b.classList.remove("unavailable");
  b.title = t("Menu.btnAnalyze.btnFlashAnalyze");
  b.dataset.key = "toolbar.flash";
  b.onclick = () => openPopupMenu(b, FLASH_MENU);
  return b;
}

/** selectAllowMore / selectAvoidMore: the region's limit popup below the button. */
function limitButton(allow: boolean, tip: string): HTMLElement {
  const b = iconButton("chevron-down", tip, undefined, "more");
  b.classList.remove("unavailable");
  b.title = tip;
  b.dataset.key = allow ? "toolbar.force-allow-options" : "toolbar.force-avoid-options";
  b.onclick = () => openPopupMenu(b, limitPopup(allow));
  return b;
}

/** A toolbar button running `command`, or reporting that its capability is not available yet. */
function marked(el: HTMLElement, command: string | undefined, tip: string): HTMLElement {
  const entry = command ? COMMANDS[command] : undefined;
  el.setAttribute("role", "button");
  if (entry) {
    el.title = tip;
    el.dataset.key = command;
    el.onclick = entry.run;
  } else {
    el.title = tip ? `${tip} — ${product("unavailable")}` : product("unavailable");
    el.classList.add("unavailable");
    el.onclick = unavailable;
  }
  return el;
}

/** 功能可用性表: while the open record's 棋类 cannot use function `id`, its control is disabled
 *  (off ink, aria-disabled, a press does nothing) and its tooltip gives the reason; its own
 *  tooltip comes back with the record that can use it. */
function typed(el: HTMLElement, id: string): HTMLElement {
  const press = el.onclick;
  el.onclick = (e) => {
    if (!gameTypeReason(id)) press?.call(el, e);
  };
  let ownTitle: string | null = null;
  updaters.push(() => {
    const reason = gameTypeReason(id);
    el.classList.toggle("disabled", reason !== null);
    el.setAttribute("aria-disabled", String(reason !== null));
    if (reason) {
      ownTitle ??= el.title;
      const text = reasonText(reason);
      if (el.title !== text) el.title = text;
    } else if (ownTitle !== null) {
      el.title = ownTitle;
      ownTitle = null;
    }
  });
  return el;
}

function iconButton(name: IconName, tip: string, command?: string, cls = ""): HTMLElement {
  const b = document.createElement("span");
  b.className = `tb-icon ${cls}`;
  b.setAttribute("aria-label", tip);
  b.append(icon(name));
  return marked(b, command, tip);
}

function pill(text: string, cls = "", command?: string): HTMLElement {
  const b = document.createElement("span");
  b.className = `tb-pill ${cls}`;
  b.textContent = text;
  return marked(b, command, "");
}

/** Shows `items` while `shown` holds: a 自定义内容 choice, or function search revealed it. */
function showWhile(shown: () => boolean, ...items: HTMLElement[]): HTMLElement[] {
  updaters.push(() => {
    const display = shown() ? "" : "none";
    for (const item of items) if (item.style.display !== display) item.style.display = display;
  });
  return items;
}

/** A capsule: one raised surface around a group of related controls, which wraps as a whole.
 *  With `shown` it shows only while that holds. */
function capsule(shown: (() => boolean) | null, ...items: HTMLElement[]): HTMLElement {
  const cap = document.createElement("span");
  cap.className = "tb-cap";
  cap.append(...items);
  if (shown) showWhile(shown, cap);
  return cap;
}

/** A capsule that shows only while one of its controls does (and `shown`, when given, holds), so
 *  hiding all of them leaves no empty capsule. Its updater follows the ones its controls made, so it
 *  sees what they showed. */
function filledCapsule(shown: (() => boolean) | null, ...items: HTMLElement[]): HTMLElement {
  return capsule(() => (shown?.() ?? true) && items.some((item) => item.style.display !== "none"), ...items);
}

/** One row of the toolbar; it takes no room while nothing in it shows. */
function row(...items: HTMLElement[]): HTMLElement {
  const r = document.createElement("div");
  r.className = "tb-row";
  r.append(...items);
  updaters.push(() => {
    const display = items.some((item) => !item.classList.contains("tb-grow") && item.style.display !== "none") ? "" : "none";
    if (r.style.display !== display) r.style.display = display;
  });
  return r;
}

/** The free space of a row: what follows it sits at the row's end. */
function spacer(): HTMLElement {
  const s = document.createElement("span");
  s.className = "tb-grow";
  return s;
}

/** A parameter (komiPanel / pdaFieldPanel / wrnFieldPanel) or a captioned set of choices inside a
 *  capsule. */
function group(cls: string, ...items: HTMLElement[]): HTMLElement {
  const g = document.createElement("span");
  g.className = `tb-group ${cls}`;
  g.append(...items);
  return g;
}

/** A caption inside a capsule. Its colour sets it apart from the values, so the colon some
 *  languages' strings end with is left out. */
function label(text: string): HTMLElement {
  const s = document.createElement("span");
  s.className = "tb-label";
  s.textContent = text.replace(/[:：]\s*$/, "");
  return s;
}

/** 选点 黑 / 白 (chkShowBlack / chkShowWhite, Menu.java:9714-9753): one colour's candidates. */
function candidateCheck(text: string, black: boolean): HTMLElement {
  const c = document.createElement("input");
  c.type = "checkbox";
  c.className = "tb-check";
  c.dataset.key = black ? "toolbar.candidates-black" : "toolbar.candidates-white";
  c.onchange = () => setCandidateSide(black, c.checked);
  updaters.push(() => (c.checked = black ? boardUi.showBlack : boardUi.showWhite));
  const l = document.createElement("label");
  l.className = "tb-checklabel";
  l.append(c, document.createTextNode(text));
  return l;
}

/** A check box with its text after it (JFontCheckBox). */
function checkLabel(text: string, key: string): { box: HTMLInputElement; label: HTMLElement } {
  const box = document.createElement("input");
  box.type = "checkbox";
  box.className = "tb-check";
  box.dataset.key = key;
  const label = document.createElement("label");
  label.className = "tb-checklabel";
  label.append(box, document.createTextNode(text));
  return { box, label };
}

function shownGroup(group: TopGroup): () => boolean {
  return () => topGroupShown(group);
}

/** Toolbar analysis changes sent but not yet shown by the projection (SetAnalysisSettings replaces
 *  every analysis setting). */
const analysisDraft = new PendingChanges<AnalysisSettings>();
registerViewHandler((view) => analysisDraft.settle(view.settings.engine.analysis));

/** The analysis settings with the toolbar's pending changes over the projection. */
function analysisSettings(): AnalysisSettings | undefined {
  const s = state.view?.settings.engine.analysis;
  return s && analysisDraft.over(s);
}

function saveAnalysis(change: Partial<AnalysisSettings>): void {
  const s = state.view?.settings.engine.analysis;
  if (!s) return;
  void run({ type: "SetAnalysisSettings", settings: analysisDraft.send(s, change) }).then((result) => {
    analysisDraft.answered(result, state.view?.settings.engine.analysis);
    // A refused change leaves the fields: they show the settings again.
    if (!taken(result)) refreshButtons();
  });
}

/** IntDocument (IntDocument.java:25-50): an edit is taken only when the whole text is still an
 *  int; deleting is always taken. Negative numbers have no meaning as a limit here. */
function intText(text: string): boolean {
  return text === "" || (/^\d+$/.test(text) && Number(text) <= 2147483647);
}

/** 时间 chkTime + txtTimeLimit and 计算 chkPlayOut + txtPlayOutsLimit (Menu.java:6502-6587,
 *  7124-7137): the check writes limit-time / limit-playout and enables the field; every edit of
 *  the field writes its number (an empty field keeps the value, Utils.parseTextToLong). Each
 *  change lets an analysis a limit stopped go on when it is within the new limits. Both are
 *  separate toolbar items, so the field may wrap away from its check box as in Java. The arrows
 *  step a second or a hundred visits. */
function limitControl(time: boolean): HTMLElement[] {
  const { box, label } = checkLabel(time ? t("Menu.chkTime") : t("Menu.chkPlayOut"), time ? "toolbar.limit-time" : "toolbar.limit-visits");
  label.classList.add("fit");
  const field = document.createElement("input");
  field.className = `tb-input ${time ? "time-limit" : "visit-limit"}`;
  field.inputMode = "numeric";
  field.min = "0";
  field.step = time ? "1" : "100";
  field.dataset.key = time ? "toolbar.limit-time-value" : "toolbar.limit-visits-value";
  field.setAttribute("aria-label", time ? t("Menu.chkTime") : t("Menu.chkPlayOut"));
  let taken = "";
  box.onchange = () => {
    field.disabled = !box.checked;
    saveAnalysis(time ? { limitTime: box.checked } : { limitPlayout: box.checked });
  };
  field.addEventListener("input", () => {
    if (!intText(field.value)) {
      field.value = taken;
      return;
    }
    taken = field.value;
    if (taken === "") return;
    saveAnalysis(time ? { maxAnalyzeTimeSeconds: Number(taken) } : { limitPlayouts: Number(taken) });
  });
  updaters.push(() => {
    const s = analysisSettings();
    if (!s) return;
    box.checked = time ? s.limitTime : s.limitPlayout;
    field.disabled = !box.checked;
    if (document.activeElement === field) return;
    const value = String(time ? s.maxAnalyzeTimeSeconds : s.limitPlayouts);
    if (field.value !== value) field.value = taken = value;
  });
  at(time ? "toolbar.time-limit" : "toolbar.visit-limit", box);
  return [label, stepper(field)];
}

/** 候选点 (SuggestionLimitField, the newer Java's Menu.java:4538-4541, 9264-9279): 综合设置's 候选点上限
 *  (limit-max-suggestion, 0 for every candidate) with its name before it. Every edit that leaves a
 *  whole number writes it, and the board shows that many candidates at once; an empty field keeps
 *  the limit (Utils.parseTextToInt). The arrows step it by one. The field shows the limit 综合设置
 *  saved unless it is being edited. */
function suggestionLimitControl(): HTMLElement[] {
  const name = t("Menu.lblSuggestionLimit");
  const tip = t("Menu.txtSuggestionLimit.toolTip");
  const field = document.createElement("input");
  field.className = "tb-input suggestion-limit";
  field.inputMode = "numeric";
  field.min = "0";
  field.step = "1";
  field.title = tip;
  field.dataset.key = "toolbar.suggestion-limit";
  field.setAttribute("aria-label", name);
  let taken = "";
  field.addEventListener("input", () => {
    if (!intText(field.value)) {
      field.value = taken;
      return;
    }
    taken = field.value;
    if (taken !== "" && Number(taken) !== analysisSettings()?.limitMaxSuggestion) saveAnalysis({ limitMaxSuggestion: Number(taken) });
  });
  updaters.push(() => {
    const s = analysisSettings();
    if (!s || document.activeElement === field) return;
    const value = String(s.limitMaxSuggestion);
    if (field.value !== value) field.value = taken = value;
  });
  const caption = label(name);
  caption.title = tip;
  return [caption, stepper(field)];
}

/** 限制 (Menu.lblLimit, Menu.java:9698-9712): shown while any of its limits is. */
function limitCapsule(): HTMLElement {
  const time = shownGroup("showTimeLimit");
  const visits = shownGroup("showVisitLimit");
  const suggestions = shownGroup("showSuggestionLimit");
  return capsule(
    () => time() || visits() || suggestions(),
    group(
      "choices",
      label(t("Menu.lblLimit")),
      ...showWhile(time, ...limitControl(true)),
      ...showWhile(visits, ...limitControl(false)),
      ...showWhile(suggestions, ...suggestionLimitControl()),
    ),
  );
}

/** 分析 黑 / 白 (chkAnalyzeBlack / chkAnalyzeWhite, Menu.java:9754-9793, 9864-9872): the session's
 *  choice of the sides analysis goes on for after moves and browsing. */
function analyzeCheck(black: boolean): HTMLElement {
  const { box, label } = checkLabel(black ? t("Menu.Black") : t("Menu.White"), black ? "toolbar.analyze-black" : "toolbar.analyze-white");
  box.onchange = () => {
    const e = state.view?.engine;
    if (!e) return;
    void run({ type: "SetAnalyzeSides", black: black ? box.checked : e.analyze_black, white: black ? e.analyze_white : box.checked });
  };
  updaters.push(() => {
    const e = state.view?.engine;
    if (e) box.checked = black ? e.analyze_black : e.analyze_white;
  });
  if (black) at("toolbar.analyze-sides", box);
  return label;
}

/** 选点 胜率 / 计算量 / 目数 (chkShowWinrate / chkShowPlayouts / chkShowScore, Menu.java:9804-9899):
 *  the same choices as 显示 > 推荐点's items, redrawn at once. */
function candidateInfoCheck(text: string, command: string, key: string): HTMLElement {
  const entry = COMMANDS[command];
  const { box, label } = checkLabel(text, key);
  label.classList.add("fit");
  box.onchange = () => entry.run();
  updaters.push(() => (box.checked = entry.checked?.() ?? false));
  return label;
}

/** The PDA statuses on which FoxLiveSession republishes the confirmed value (publishConfirmedPda):
 *  a dynamic / unverified refusal and a failed update. */
const PDA_REPUBLISH: Record<string, true> = { "Fox.pdaDynamic": true, "Fox.pdaUnknown": true, "Fox.pdaFailed": true };

/** Menu.setPdaAndWrnByEngineForDouble (Menu.java:9623-9658): a group shows while the foreground
 *  engine is KataGo, no engine match holds the parameters (EngineGameModule.ordinaryParametersHidden:
 *  a batch exists until it has ended and given its parameters back) and its show-*-in-menu is on
 *  (or function search revealed it for this run). A KataGoPda engine has its own PDA panel
 *  instead. While 野狐 AI 直连 holds the engine its 激进度 stays shown, as it was before these
 *  settings. */
function kataGroupShown(param: KataParam): boolean {
  const v = state.view;
  if (param === "Pda" && foxOwnsEngine()) return true;
  if (!v?.engine.foreground?.katago || matchActive(v)) return false;
  if (param === "Pda" && kataGoPda()) return false;
  const saved = v.settings.engine.kata_params;
  return kataRevealed[param] || (param === "Pda" ? saved.showPda : saved.showWrn);
}

/** 激进度 chkPDA / txtGfPDA and 广度 chkWRN / txtWRN (Menu.java:6174-6447). The check box or each
 *  edit of the value sends the value (0 when unchecked or not a number) to the foreground KataGo at
 *  once, except a checked 广度 whose text is not a number in 0..2, which stays here. A 激进度
 *  outside -3..3 or such a 广度 turns the field red. The arrows, ↑ / ↓ and the wheel
 *  step 激进度 by 0.1 and 广度 by 0.01 within those ranges. The group shows the values the engine reports when
 *  it starts (Menu.setPdaAndWrn), not the answers to its own sets, and is disabled while the
 *  engine is not free for it (refreshBreadthAdmission).
 *
 *  While 野狐 AI 直连 holds the engine every PDA check and text edit is the session's PDA intent
 *  (FoxLiveSession.submitPda) and the PDA controls show its confirmed value whenever that changes,
 *  and again after an intent is refused or an update fails (setUseGfPda, Menu.java:11124-11131). */
function kataGroup(param: KataParam): HTMLElement {
  const pda = param === "Pda";
  const tip = pda ? t("Menu.chkPDA.toolTopText") : t("Menu.chkWRN.toolTopText");
  const box = document.createElement("input");
  box.type = "checkbox";
  box.className = "tb-check";
  box.title = tip;
  const value = document.createElement("input");
  value.className = "tb-input";
  value.inputMode = "decimal";
  value.step = pda ? "0.1" : "0.01";
  value.min = pda ? "-3" : "0";
  value.max = pda ? "3" : "2";
  value.title = tip;
  box.dataset.key = pda ? "toolbar.pda" : "toolbar.wrn";
  value.dataset.key = pda ? "toolbar.pda-value" : "toolbar.wrn-value";
  const foxLive = () => pda && foxOwnsEngine();
  // The foreground engine's read-back last shown; `undefined` shows the next one in any case.
  let shownReadBack: string | null | undefined = undefined;
  let wasFox = false;
  // An engine match held the parameters at the last update.
  let held = false;
  const use = (enabled: boolean, text: string) => {
    box.checked = enabled;
    value.value = text;
    value.disabled = box.disabled || !enabled;
    value.classList.toggle("invalid", kataValueInvalid(param, text));
  };
  kataToolbarUse[param] = use;
  kataToolbarState[param] = () => ({ enabled: box.checked, text: value.value });
  const send = (enabled: boolean) => {
    // OrdinaryBreadth.validDraft: a checked 广度 takes only a number in 0..2. An invalid draft
    // stays here (the field turns red) and reaches neither the engine nor the result cache.
    if (param === "Wrn" && enabled && kataValueInvalid(param, value.value)) return;
    const v = enabled ? (parseJavaDouble(value.value) ?? 0) : 0;
    void run({ type: "SetKataParam", param, enabled, value: v });
  };

  let foxShown: number | null = null;
  let foxStatus = "";
  let foxEdits = 0;
  // Assigning the controls fires neither click nor input, so showing sends no new intent.
  const foxShow = (confirmed: number | null) => {
    foxShown = confirmed;
    box.checked = confirmed !== null && confirmed !== 0;
    value.value = confirmed === null ? "" : javaDouble(confirmed);
    value.disabled = confirmed !== null && confirmed === 0;
  };
  // A refusal leaves the status as it was when the same draft is refused again, so the view
  // after each intent decides; only the latest edit may reset the controls it was typed into.
  const foxSubmit = (draft: string) => {
    const edit = ++foxEdits;
    void submitFoxPda(draft).then((fox) => {
      if (fox && edit === foxEdits && foxOwnsEngine() && PDA_REPUBLISH[fox.pda_status_key] === true) foxShow(fox.confirmed_pda);
    });
  };

  box.onclick = () => {
    value.disabled = !box.checked;
    if (foxLive()) {
      foxSubmit(box.checked ? value.value : "0");
      return;
    }
    if (!box.checked && value.classList.contains("invalid")) {
      value.value = "";
      value.classList.remove("invalid");
    }
    send(box.checked);
  };
  value.addEventListener("input", () => {
    if (foxLive()) {
      foxSubmit(value.value);
      return;
    }
    value.classList.toggle("invalid", kataValueInvalid(param, value.value));
    send(box.checked);
  });
  const name = document.createElement("label");
  name.className = "tb-checklabel";
  name.title = tip;
  const control = pda ? box : at("toolbar.wrn", box);
  name.append(control, document.createTextNode(pda ? t("Menu.separateLblPda") : t("Menu.separateLblWrn")));
  const g = group(pda ? "pda" : "wrn", name, stepper(value, { format: javaDouble }));
  updaters.push(() => {
    const display = kataGroupShown(param) ? "" : "none";
    if (g.style.display !== display) g.style.display = display;
    if (foxLive()) {
      box.disabled = false;
      const confirmed = state.view?.fox.confirmed_pda ?? null;
      const status = state.view?.fox.pda_status_key ?? "";
      const republish = status !== foxStatus && PDA_REPUBLISH[status] === true;
      foxStatus = status;
      if (!wasFox || confirmed !== foxShown || republish) foxShow(confirmed);
      wasFox = true;
      return;
    }
    if (wasFox) {
      // The session gave the engine back: show the engine's own value again.
      wasFox = false;
      foxStatus = "";
      shownReadBack = undefined;
    }
    const params = state.view?.engine.kata_params;
    box.disabled = ((pda ? params?.pda_unavailable : params?.wrn_unavailable) ?? null) !== null;
    value.disabled = box.disabled || !box.checked;
    const reported = (pda ? params?.pda : params?.wrn) ?? null;
    // Menu.refreshRestoredParameters: once the batch gave the values back, the group shows what
    // the engine holds now, unless it already gives that value (matchesEffectiveValue).
    if (matchActive()) held = true;
    else if (held) {
      held = false;
      const effective = box.checked ? parseJavaDouble(value.value) : 0;
      if (reported !== null && effective !== reported) use(reported !== 0, reported === 0 ? "0" : javaDouble(reported));
    }
    const readBack = (pda ? params?.pda_read_back : params?.wrn_read_back) ?? null;
    if (readBack === shownReadBack || document.activeElement === value) return;
    shownReadBack = readBack;
    if (reported !== null) use(reported !== 0, reported === 0 ? "0" : javaDouble(reported));
  });
  return g;
}

/** more2 "..." (Menu.java:6101-6116): a KataGoPda engine's own window (KataGoPda 激进度设置); with
 *  another KataGo the 引擎参数 window located at its 激进度 row, which holds the 黑方／白方 choice and
 *  where dynamic PDA is set. Java shows it only in a KataGoPda engine's own PDA panel; here it
 *  follows every foreground KataGo outside engine games, hidden like the ordinary groups while a
 *  batch holds the parameters. */
function pdaIdleShown(): boolean {
  const v = state.view;
  return !!v?.engine.foreground?.katago && !matchActive(v);
}

/** A KataGoPda engine's own PDA panel, lblCustomPda and txtPDA (Menu.java:5943-5965, 9658-9661,
 *  9970-9986): the label without a colon and the engine's PDA as it reports it ("%.3f"), shown
 *  until the field is being edited. Each edit that leaves a number sets it on the engine
 *  (`kata-set-param playoutDoublingAdvantage`); empty, "-" or "." send nothing. The arrows step it
 *  by 0.1. While 野狐 AI 直连 holds the engine its own 激进度 group shows instead. */
function customPdaGroup(): HTMLElement {
  const value = document.createElement("input");
  value.className = "tb-input custom-pda";
  value.inputMode = "decimal";
  value.step = "0.1";
  value.dataset.key = "toolbar.customPda";
  value.setAttribute("aria-label", t("Menu.chkPDA.toolTopText"));
  value.addEventListener("input", () => {
    const pda = parseJavaDouble(value.value);
    if (pda !== null) void run({ type: "SetKataParam", param: "Pda", enabled: true, value: pda });
  });
  const g = group("custom-pda", label(t("Menu.separateLblPda")), stepper(value, { format: (pda) => pda.toFixed(3) }));
  let shown: number | null | undefined = undefined;
  updaters.push(() => {
    const display = kataGoPda() && !foxOwnsEngine() && pdaIdleShown() ? "" : "none";
    if (g.style.display !== display) g.style.display = display;
    const pda = state.view?.engine.custom_pda.pda ?? null;
    if (pda === shown || document.activeElement === value) return;
    shown = pda;
    value.value = pda === null ? "" : pda.toFixed(3);
  });
  return g;
}

function pdaMoreButton(): HTMLElement {
  const b = document.createElement("span");
  b.className = "tb-icon pda-more";
  b.append(icon("more"));
  b.title = t("Accessibility.pdaOptions");
  b.setAttribute("role", "button");
  b.setAttribute("aria-label", t("Accessibility.pdaOptions"));
  b.dataset.key = "toolbar.pdaMore";
  // Function search's engine.pda (Menu.topFunctionTarget → more2).
  at("engine.pda", b);
  b.onclick = () => void (kataGoPda() ? openCustomPda() : openEngineParameters(true));
  updaters.push(() => {
    const display = pdaIdleShown() ? "" : "none";
    if (b.style.display !== display) b.style.display = display;
  });
  return b;
}

let pdaSideEls: HTMLElement[] = [];

/** 激进度's 黑方／白方 after its "…": the side the 激进度 favours whoever is to move (KataGo
 *  `playoutDoublingAdvantagePla`), shown while the 激进度 group is and its 激进度 is not 0 (the check
 *  box on, a nonzero number), and the foreground engine is a Go engine (a 五子棋 or Caro engine
 *  takes no side). The saved choice is lit; choosing the other sends it at once, and
 *  choosing the lit one gives it back to an engine a GTP console write moved to the other. The
 *  引擎参数 window's 激进度 row shows the same choice. Unavailable while the 激进度 is. */
function pdaSideButtons(): HTMLElement[] {
  pdaSideEls = (["Black", "White"] as Stone[]).map((side) => {
    const { name, tip } = pdaSide(side);
    const b = document.createElement("span");
    b.className = "tb-pill pda-side";
    b.textContent = name;
    b.title = tip;
    b.setAttribute("role", "button");
    b.setAttribute("aria-label", tip);
    b.dataset.key = `toolbar.pdaSide${side}`;
    b.onclick = () => {
      if (b.getAttribute("aria-disabled") === "true") return;
      void run({ type: "SetKataPdaSide", side });
    };
    updaters.push(() => {
      const pda = kataToolbarState.Pda?.();
      const shown = kataGroupShown("Pda") && !foxOwnsEngine() && pdaSideEngine() && !!pda && pdaSideShown(pda.enabled, pda.text);
      const display = shown ? "" : "none";
      if (b.style.display !== display) b.style.display = display;
      const v = state.view;
      const lit = v?.settings.engine.kata_params.pdaFavoredSide === side;
      b.classList.toggle("on", lit);
      b.setAttribute("aria-pressed", String(lit));
      const off = (v?.engine.kata_params.pda_unavailable ?? null) !== null;
      b.classList.toggle("disabled", off);
      b.setAttribute("aria-disabled", String(off));
    });
    return b;
  });
  return pdaSideEls;
}

/** Whether the toolbar shows its 激进度 黑方／白方 now, where a game's 激进度 notice can send the
 *  player (else to the 引擎参数 window). */
export function pdaSideButtonsShown(): boolean {
  return pdaSideEls.some((b) => b.getClientRects().length > 0);
}

/** A toolbar field's draft belongs to the record shown when it was begun: the returned function
 *  gives that record as the field commits (the record shown now when nothing was typed first). */
function draftRecord(field: HTMLInputElement): () => number | null {
  let begun: number | null | undefined;
  field.addEventListener("input", () => { if (begun === undefined) begun = shownRecord(); });
  field.addEventListener("blur", () => { begun = undefined; });
  return () => {
    const record = begun === undefined ? shownRecord() : begun;
    begun = undefined;
    return record;
  };
}

/** 贴目: typed in, or stepped by 0.5 with the arrows, ↑ / ↓ and the wheel; Enter or leaving the
 *  field sets it, on the record shown when it was typed. */
function komiField(): HTMLElement {
  const control = document.createElement("input"); control.id = "komiField"; control.className = "tb-input"; control.dataset.key = "toolbar.komi";
  control.type = "number"; control.step = "0.5"; control.setAttribute("aria-label", t("Menu.komi"));
  const record = draftRecord(control);
  control.onchange = () => {
    const typedFor = record();
    if (control.value.trim() && Number.isFinite(Number(control.value))) void run({ type: "SetKomi", komi: Number(control.value) }, typedFor);
  };
  control.onkeydown = (event) => { if (event.key === "Enter") control.blur(); };
  return stepper(control, { titles: [t("Accessibility.increaseKomi"), t("Accessibility.decreaseKomi")] });
}

/** 和棋归属 in 贴目's place on a Gomoku record: the session's draw bias (−10…+10), typed in or
 *  stepped by 1, then the side a draw counts for with its share of a draw (各半 at 0). Its tooltip
 *  says what it does. */
function drawBiasGroup(): HTMLElement {
  const lean = drawLeanMark("toolbar.draw-lean");
  const shown = () => state.view?.draw_bias ?? 0;
  const { field, box } = drawBiasField("toolbar.draw-bias", shown, (n) => {
    lean.set(n);
    void run({ type: "SetDrawBias", value: n }, record());
  });
  const record = draftRecord(field);
  field.id = "drawBiasField";
  field.className = "tb-input";
  field.setAttribute("aria-label", product("drawBias"));
  field.onkeydown = (event) => { if (event.key === "Enter") field.blur(); };
  const g = group("draw-bias", label(product("drawBias")), box, lean.el);
  g.dataset.key = "toolbar.draw-bias-group";
  g.title = product("drawBiasTip");
  updaters.push(() => {
    const value = shown();
    if (document.activeElement !== field && field.value !== drawBiasText(value)) field.value = drawBiasText(value);
    if (document.activeElement !== field) lean.set(value);
  });
  return g;
}

/** The arrow beside 新建空白棋盘: 文件 > 新建's list of new records below it. The icon itself makes a
 *  record of the open record's game type, rule and size. */
function newRecordButton(): HTMLElement {
  const tip = product("newRecordKinds");
  const b = iconButton("chevron-down", tip, undefined, "more");
  b.classList.remove("unavailable");
  b.title = tip;
  b.dataset.key = "toolbar.new-record-kinds";
  b.onclick = () => openPopupMenu(b, NEW_RECORD_MENU);
  return b;
}

/** The search features button (Menu.java:8660-8685): the search icon and the title, which
 *  collapses to the icon alone below a 900 px wide window. A press does not focus it, so the
 *  control that had the focus gets it back when the search is cancelled. */
function searchButton(): HTMLElement {
  const title = t("FunctionSearch.title");
  const b = document.createElement("span");
  b.className = "tb-search";
  b.dataset.key = "function.search";
  b.title = title;
  b.setAttribute("role", "button");
  b.setAttribute("aria-label", title);
  const text = document.createElement("span");
  text.className = "label";
  b.append(icon("search"), text);
  const fit = () => {
    const narrow = window.innerWidth < 900;
    text.textContent = narrow ? "" : title;
    b.classList.toggle("collapsed", narrow);
  };
  fit();
  window.addEventListener("resize", fit);
  // Decided on the press: a text control keeps the focus (preventDefault) and the press has not
  // yet closed an open menu, so both still refuse the search as the shortcut does. Enter / Space
  // on the focused button decide at the click.
  let admitted: boolean | null = null;
  b.addEventListener("mousedown", (e) => {
    e.preventDefault();
    admitted = !functionSearchRefused();
  });
  b.onclick = () => {
    if (admitted ?? !functionSearchRefused()) void openFunctionSearch();
    admitted = null;
  };
  return b;
}

/** newGamePopup (Menu.java:9109-9135): Genmove, 分析模式 and 引擎对局. */
const NEW_GAME_POPUP: MenuNode[] = [
  { t: "item", key: "Menu.newGenmoveGame", id: "menu.newGenmoveGame" },
  { t: "item", key: "Menu.newAnalyzeModeGame", id: "menu.newAnalyzeModeGame" },
  { t: "item", key: "Menu.newEngineGame", id: "menu.newEngineGame" },
];

function gamePill(text: string, cls: string, key: string, run: () => void): HTMLElement {
  const b = document.createElement("span");
  b.className = `tb-pill ${cls}`;
  b.textContent = text;
  b.dataset.key = key;
  b.setAttribute("role", "button");
  b.onclick = run;
  return b;
}

/** The double menu's game controls (toggleDoubleMenuGameStatus, Menu.java:10321-10362): 新对局
 *  becomes the red 结束对局 while a 人机对弈 game or an 引擎对战 batch runs, 暂停 / 继续 is enabled
 *  only then, 对局参数 follows an analysis-mode batch (Menu.java:8666, EngineGameParameterControls)
 *  and 认输 is shown only in 人机对弈. */
function gameControls(): HTMLElement[] {
  const newGame = gamePill(t("Menu.newGameBtn"), "newgame", "game-new", () => openPopupMenu(newGame, NEW_GAME_POPUP));
  const stop = at("toolbar.game-stop", gamePill(t("Menu.endGameBtn"), "newgame danger", "game-end", () => COMMANDS["toolbar.game-stop"].run()));
  const pause = at("toolbar.game-pause", gamePill(t("Menu.pauseGameBtn"), "pause", "game-pause", () => { if (state.view?.game || state.view?.engine_match) COMMANDS["toolbar.game-pause"].run(); }));
  const params = gamePill(t("EngineGameParameters.entry"), "pause", "game-parameters", () => {
    if (parametersGame()) void openMatchParameters();
  });
  const resign = at("toolbar.game-resign", gamePill(t("Menu.resignBtn"), "pause danger", "game-resign", () => COMMANDS["toolbar.game-resign"].run()));
  updaters.push(() => {
    const game = state.view?.game;
    // EngineGameSnapshot.playing(): between games of a batch the 新对局 button is back.
    const match = matchPlaying() ? state.view?.engine_match : null;
    newGame.style.display = game || match ? "none" : "";
    stop.style.display = game || match ? "" : "none";
    resign.style.display = game ? "" : "none";
    const idle = !game && !match;
    pause.classList.toggle("disabled", idle);
    pause.setAttribute("aria-disabled", String(idle));
    const paused = match ? match.phase === "Paused" : game?.phase === "Paused";
    const text = paused ? t("Menu.continueGameBtn") : t("Menu.pauseGameBtn");
    if (pause.textContent !== text) pause.textContent = text;
    refreshParametersButton(params);
  });
  return [newGame, stop, pause, params, resign];
}

/** byoyomiTime (Menu.java:7507-7512, bold 15): the human's clock while the win-rate graph is
 *  hidden; with the graph shown the clock is drawn in the statistics strip (drawContDownForHuman). */
function clockLabel(): HTMLElement {
  const label = document.createElement("span");
  label.className = "tb-label tb-clock";
  label.dataset.key = "game.clock";
  updaters.push(() => {
    const v = state.view;
    const text = v?.game?.clock && !v.settings.layouts.definition.panels.winrate_graph ? `  ${clockText(v.game.clock)}` : "";
    if (label.textContent !== text) label.textContent = text;
    label.style.display = text ? "" : "none";
  });
  return label;
}

/** 在线棋谱: one entry for Java's btnFoxKifu / btnTencentKifu (Menu.java:8353-8384) and OGS
 *  (`KifuBrowseControls.button(…, "ogs", …)`), opening the 在线棋谱 window at the platform it last
 *  showed; the tip names that platform. 同步 > 野狐棋谱 / 腾讯棋谱 / OGS棋谱 stay as they were. */
function onlineKifuButton(): HTMLElement {
  const b = pill(t("OnlineKifu.title"), "", "toolbar.online-kifu");
  const tip = () => {
    // A greyed button's tooltip is its reason (`typed`).
    if (gameTypeReason("toolbar.online-kifu")) return;
    const text = onlineKifuTarget();
    if (b.title !== text) b.title = text;
  };
  tip();
  // The window changes the platform: the tip is read again whenever the pointer or focus arrives.
  b.addEventListener("pointerenter", tip);
  b.addEventListener("focus", tip);
  return typed(b, "toolbar.online-kifu");
}

/** btnDoubleMenu (Menu.java:7534-7550, 8259): first in the row while its 自定义内容 choice is on.
 *  The row shows only 分开, so the button shows the up chevron, which turns the row to 合并. */
function doubleMenuButton(): HTMLElement {
  const b = document.createElement("span");
  b.className = "tb-icon";
  b.dataset.key = "toolbar.double-menu";
  b.title = t("Accessibility.toolbarDetailsDescription");
  b.setAttribute("role", "button");
  b.setAttribute("aria-label", t("Accessibility.toolbarDetailsDescription"));
  b.append(icon("chevron-up"));
  b.onclick = toggleDoubleMenu;
  return b;
}

/** 选点 (lblShowCandidate, Menu.java:9874-9899): shown with either 黑 / 白 or 胜率 / 计算量 / 目数,
 *  the two parts divided while both show. */
function candidateCapsule(): HTMLElement {
  const sides = shownGroup("showCandidateSides");
  const info = shownGroup("showCandidateInfo");
  return capsule(
    () => sides() || info(),
    group(
      "choices",
      label(t("Menu.lblShowCandidate")),
      ...showWhile(sides, at("toolbar.candidate-sides", candidateCheck(t("Menu.Black"), true)), candidateCheck(t("Menu.White"), false)),
    ),
    ...showWhile(
      info,
      group(
        "choices",
        at("toolbar.candidate-info", candidateInfoCheck(t("Menu.winrate"), "menu.suggestion1", "toolbar.candidate-winrate")),
        candidateInfoCheck(t("Menu.visits"), "menu.suggestion2", "toolbar.candidate-visits"),
        candidateInfoCheck(t("Menu.score"), "menu.suggestion3", "toolbar.candidate-score"),
      ),
    ),
  );
}

/** DESIGN.md 工具栏: wrapping may not leave the workbench less than this share of the window's
 *  height; below it the toolbar is one row. */
const WORKBENCH_SHARE = 0.5;
/** The gap the 更多 panel keeps from 更多 and the window's edges, as the menus' dropdowns do. */
const EDGE = 4;

let toolbarHost: HTMLElement | null = null;
let overflowPanel: HTMLElement | null = null;
/** The controls 更多 holds, in bar order. */
let overflowed: HTMLElement[] = [];
let showOverflow: (open: boolean) => void = () => {};

/** The toolbar as one row (自动换行 off, or wrapping would leave the workbench less than half the
 *  window's height): the controls that do not fit move, with every control after them in bar
 *  order, to a panel under 更多 at the row's end, and come back when the row has room. The panel
 *  is the toolbar's own ground with the same capsules, so fields and check boxes work there too.
 *  A button in it acts and closes it, as a menu item does, unless it opened a popup: the panel
 *  stays under the popup, whose close gives the focus back to the button. A press outside it, Esc
 *  or Tab away close it as well. The returned updater lays the bar out again when the window, the bar's shown
 *  controls or their sizes have changed since the last layout. */
function overflowLayout(host: HTMLElement, rows: HTMLElement[], panel: HTMLElement, settle: () => void): () => void {
  const homes = rows.map((row) => ({ row, children: [...row.children] }));
  const controls = homes.flatMap((home) => home.children).filter((c): c is HTMLElement => c instanceof HTMLElement && !c.classList.contains("tb-grow"));
  const tip = t("BottomToolbar.moreActions");
  const button = iconButton("more", tip);
  button.classList.remove("unavailable");
  button.title = tip;
  button.dataset.key = "toolbar.more";
  // Made after toolbarKeys took the bar's items: like them, the arrows focus it, Tab does not.
  button.tabIndex = -1;
  button.setAttribute("aria-controls", panel.id);
  button.setAttribute("aria-expanded", "false");
  const more = capsule(null, button);
  more.classList.add("tb-more");
  more.style.display = "none";
  host.append(more);
  panel.setAttribute("role", "group");
  panel.setAttribute("aria-label", tip);
  toolbarHost = host;
  overflowPanel = panel;

  const place = () => {
    const r = button.getBoundingClientRect();
    panel.style.top = `${r.bottom + EDGE}px`;
    panel.style.maxHeight = `${window.innerHeight - r.bottom - 2 * EDGE}px`;
    panel.style.left = `${Math.max(EDGE, r.right - panel.offsetWidth)}px`;
  };
  const show = (open: boolean) => {
    if (open === !panel.hidden) return;
    const focused = panel.contains(document.activeElement);
    panel.hidden = !open;
    button.classList.toggle("on", open);
    button.setAttribute("aria-expanded", String(open));
    if (open) place();
    // The focus on a control the panel took away goes to 更多.
    else if (focused) button.focus({ preventScroll: true });
    settle();
  };
  showOverflow = show;
  button.onclick = (e) => {
    show(panel.hidden);
    // Opened with the keys: the focus goes to the panel's first control.
    if (!panel.hidden && e.detail === 0) [...panel.querySelectorAll<HTMLElement>(TOOLBAR_ITEM)].find((el) => el.getClientRects().length > 0)?.focus();
  };
  panel.addEventListener("click", (e) => {
    const pressed = e.target instanceof Element ? e.target.closest('[role="button"]') : null;
    if (pressed && pressed.getAttribute("aria-disabled") !== "true" && !menuOpen()) show(false);
  });
  // Esc closes it wherever the focus is, as it closes a menu: not when it closed a menu, nor over
  // a modal dialog (the panel is inert then).
  document.addEventListener("keydown", (e) => {
    if (e.key !== "Escape" || e.defaultPrevented || panel.hidden || menuOpen() || panel.closest("[inert]")) return;
    e.preventDefault();
    e.stopPropagation();
    show(false);
  }, true);
  // A popup a button in the panel opened counts as the panel.
  const ours = (node: unknown) => node instanceof Node && (panel.contains(node) || more.contains(node) || (node instanceof Element && node.closest(".popup-anchor") !== null));
  document.addEventListener("mousedown", (e) => {
    if (!panel.hidden && !ours(e.target)) show(false);
  }, true);
  // The focus leaving both 更多 and the panel closes it. Tab off the page's first or last stop moves
  // it to no element, which a press on an item does too (the panel stays open then): with no
  // element to look at, Tab is what tells the two apart.
  let tabbing = false;
  const left = (e: FocusEvent) => {
    if (e.relatedTarget instanceof Node ? !ours(e.relatedTarget) : tabbing) show(false);
    tabbing = false;
  };
  for (const el of [panel, button]) {
    el.addEventListener("focusout", left);
    // Shift+Tab may arrive as another key (X11's ISO_Left_Tab) on the Tab key's code.
    el.addEventListener("keydown", (e) => (tabbing = e.key === "Tab" || e.code === "Tab"));
  }

  let key = "";
  let epoch = 0;
  const layout = () => {
    const main = document.getElementById("main");
    const shown = host.getClientRects().length > 0;
    const wraps = topToolbarWraps();
    const visible = controls.map((c) => (c.style.display === "none" ? "0" : "1")).join("");
    // The engine start-up notice takes its row from the workbench, as the bottom bar does.
    const notice = document.querySelector<HTMLElement>(".setup-startup-banner")?.offsetHeight;
    const next = [window.innerWidth, window.innerHeight, document.getElementById("bottombar")?.offsetHeight, notice, shown, wraps, epoch, visible].join(":");
    if (next === key) return;
    key = next;
    const focused = document.activeElement;
    if (overflowed.length > 0) {
      for (const home of homes) home.row.append(...home.children);
      overflowed = [];
    }
    more.style.display = "none";
    host.classList.toggle("nowrap", !wraps);
    if (shown && wraps && main && main.clientHeight < window.innerHeight * WORKBENCH_SHARE) host.classList.add("nowrap");
    if (shown && host.classList.contains("nowrap")) {
      const style = getComputedStyle(host);
      const end = host.getBoundingClientRect().right - parseFloat(style.paddingRight);
      const fitting = controls.filter((c) => c.getClientRects().length > 0);
      if ((fitting.at(-1)?.getBoundingClientRect().right ?? 0) > end + 0.5) {
        more.style.display = "";
        const limit = end - more.getBoundingClientRect().width - parseFloat(style.columnGap);
        const first = fitting.find((c) => c.getBoundingClientRect().right > limit + 0.5);
        overflowed = first ? controls.slice(controls.indexOf(first)) : [];
        panel.append(...overflowed);
      }
    }
    if (overflowed.length === 0) {
      more.style.display = "none";
      show(false);
    } else if (!panel.hidden) place();
    // A focused control that moved has lost the focus.
    if (focused instanceof HTMLElement && focused !== document.activeElement && focused.isConnected) focused.focus({ preventScroll: true });
  };
  // A control whose size changes (its text, the frame font) may no longer fit, or fit again.
  const sizes = new ResizeObserver(() => {
    epoch += 1;
    requestAnimationFrame(layout);
  });
  for (const c of controls) sizes.observe(c);
  return layout;
}

/** Function search locating a control 更多 holds: its panel opens so the control shows. */
export function revealOverflowedControl(control: HTMLElement): void {
  if (overflowPanel?.contains(control)) showOverflow(true);
}

/** The acceptance report's top toolbar: one row or not, the data-keys of the controls 更多 holds
 *  and whether its panel is open. */
export function topToolbarReport(): { oneRow: boolean; overflowed: string[]; open: boolean } {
  const keys = overflowed.flatMap((c) => [c, ...c.querySelectorAll<HTMLElement>("[data-key]")].flatMap((el) => (el.dataset.key ? [el.dataset.key] : [])));
  return { oneRow: toolbarHost?.classList.contains("nowrap") ?? false, overflowed: keys, open: overflowPanel ? !overflowPanel.hidden : false };
}

/** The double menu's toolbar (Menu.doubleMenu / setKomiPanelInDoubleMenu, Menu.java:8251-9931) as
 *  two rows of capsules, one capsule per 自定义内容 group: the icon groups and the search field in
 *  the upper row; the game controls, AI 陪练 / AI 解说, the engine parameters and the text
 *  buttons in the lower one. 自动换行 off keeps one row (LizzieFrame.java:14503-14507). */
export function buildToolbar(host: HTMLElement): void {
  const setup = pill(t("Menu.autoSetupButton"), "", "engine.setup");
  setup.title = t("Menu.autoSetup");
  const basic = shownGroup("showBasicButtons");
  const rules = shownGroup("showRules");
  const parameters = shownGroup("showParameters");
  const boardSize = shownGroup("showBoardSize");
  const saveLoad = shownGroup("showSaveLoad");
  const tsumego = () => state.view?.settings.tsumego.showButton !== false;
  host.append(
    row(
      capsule(shownGroup("showDoubleMenuButton"), doubleMenuButton()),
      capsule(
        basic,
        iconButton("new-file", t("Menu.btnNewFile.toolTipText"), "files.new"),
        newRecordButton(),
        iconButton("open", t("Menu.btnOpen.toolTipText"), "files.open"),
        iconButton("save", t("Menu.btnSave.toolTipText"), "files.save"),
      ),
      capsule(
        basic,
        flashButton(),
        typed(iconButton("hawkeye", t("Menu.btnHawkeye.toolTipText"), "analysis.bad-moves"), "analysis.bad-moves"),
        rankMarkButton(),
        at("toolbar.change-turn", iconButton("swap-turn", t("Menu.btnChangeTurn.toolTipText"), "toolbar.change-turn")),
        iconButton("set-main", t("Menu.btnSetMain.toolTipText"), "menu.setAsMain"),
        iconButton("back-to-main", t("Menu.btnBackMain.toolTipText"), "menu.backToMainBranch"),
        iconButton("control-panel", t("Menu.btnContrlPanel.toolTipText"), "menu.ctrlPanel"),
        ...markupTools(),
      ),
      capsule(shownGroup("showEditBar"), ...editBar()),
      capsule(
        shownGroup("showForce"),
        at("toolbar.force-allow", commandIcon("region-allow", t("Menu.selectAllowToolTipText"), "toolbar.force-allow")),
        at("toolbar.force-allow-options", limitButton(true, t("Accessibility.allowMoveOptions"))),
        at("toolbar.force-avoid", commandIcon("region-avoid", t("Menu.selectAvoidToolTipText"), "toolbar.force-avoid")),
        at("toolbar.force-avoid-options", limitButton(false, t("Accessibility.avoidMoveOptions"))),
        at("toolbar.force-clear", iconButton("clear", t("Menu.clearSelectToolTipText"), "toolbar.force-clear")),
      ),
      spacer(),
      ...showWhile(basic, searchButton()),
    ),
    row(
      capsule(shownGroup("showGameControls"), ...gameControls()),
      filledCapsule(
        null,
        ...showWhile(shownGroup("showAiCoach"), typed(buildAiCoachButton(), "game.ai-coach")),
        ...showWhile(shownGroup("showCommentary"), typed(buildCommentaryButton(), "analysis.commentary")),
      ),
      filledCapsule(
        null,
        ...showWhile(() => topGroupShown("showKomi") && !gomokuRecord(), group("komi", label(t("Menu.komi")), komiField())),
        ...showWhile(() => topGroupShown("showKomi") && gomokuRecord(), drawBiasGroup()),
        kataGroup("Pda"),
        customPdaGroup(),
        pdaMoreButton(),
        ...pdaSideButtons(),
        kataGroup("Wrn"),
      ),
      limitCapsule(),
      capsule(shownGroup("showAnalyzeSides"), group("choices", label(t("Menu.lblShowAnalyze")), analyzeCheck(true), analyzeCheck(false))),
      candidateCapsule(),
      // 基本按钮 holds these too: each shows while that and its own 自定义内容 choice are on.
      filledCapsule(
        basic,
        ...showWhile(shownGroup("showOnlineKifu"), onlineKifuButton()),
        ...showWhile(shownGroup("showStrength"), strengthButton()),
        ...showWhile(shownGroup("showAutoSetup"), setup),
      ),
      spacer(),
      capsule(
        () => rules() || parameters() || boardSize() || saveLoad() || tsumego(),
        ...showWhile(rules, pill(t("Menu.rulesBtn"), "", "engine.rules")),
        tsumegoButton(),
        ...showWhile(parameters, pill(t("Menu.paramsBtn"), "", "engine.parameters")),
        // setBoardSize opens 设置棋盘大小 (Menu.java:6145-6153).
        ...showWhile(boardSize, pill(t("Menu.gobanBtn"), "", "menu.setBoard")),
        ...showWhile(saveLoad, pill(t("Menu.saveBtn"), "", "menu.saveAndLoad")),
      ),
      clockLabel(),
    ),
  );
  const rows = [...host.querySelectorAll<HTMLElement>(":scope > .tb-row")];
  const panel = document.createElement("div");
  panel.id = "toolbarOverflow";
  panel.hidden = true;
  host.after(panel);
  const settle = toolbarKeys(host, t("Menu.topToolBar"), { panel, show: (open) => showOverflow(open) });
  // After every other updater, so the layout sees what they showed or hid, and the Tab stop what
  // the layout moved.
  updaters.push(overflowLayout(host, rows, panel, settle), settle);
}

/** btnPlayerStrengthEstimate (Menu.java:8386-8404): 棋力评估 with the menu item's text as its tip. */
function strengthButton(): HTMLElement {
  const b = pill(t("Menu.playerStrengthEstimateButton"), "", "menu.playerStrengthEstimate");
  b.title = t("Menu.playerStrengthEstimate");
  return typed(b, "menu.playerStrengthEstimate");
}

/** Menu.tsumeGoBtn: 死活题, shown while 自定义工具栏 > 死活 is on (show-tsume-go-menu). */
function tsumegoButton(): HTMLElement {
  const b = pill(t("Menu.tsumeGoBtn"), "", "game.tsumego");
  b.dataset.key = "toolbar.tsumego";
  updaters.push(() => {
    const display = state.view?.settings.tsumego.showButton === false ? "none" : "";
    if (b.style.display !== display) b.style.display = display;
  });
  return typed(b, "game.tsumego");
}

/** The komi field shows the current game komi (txtKomi: String.valueOf(double), so 6 is "6.0");
 *  the edit and markup buttons show the current selection. */
export function renderToolbar(): void {
  const komi = document.getElementById("komiField") as HTMLInputElement | null;
  const k = state.view?.komi;
  const value = k === undefined ? "" : javaDouble(k);
  if (komi && document.activeElement !== komi && komi.value !== value) komi.value = value;
  refreshButtons();
}
