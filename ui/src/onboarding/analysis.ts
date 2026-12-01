// 分析习惯: the rows of Java's FirstUseSettings (FirstUseSettings.java:33-766) other than the language
// (开始, or 界面主题 when opened again) and the win-rate perspective (胜率图): 选点信息 with
// 自定义显示顺序, what the board shows under the mouse, the candidate and variation limits, the
// limit of one move's analysis and the Lizzie cache, each help as its own message, and the wheel
// hint. 加载默认设置 changes only this page; 下一步 saves it at once (SaveInitSettings), refused or
// saved as a whole.
import { run, state } from "../app";
import type { AnalysisSettings, DisplaySettings } from "../contract/generated";
import { icon } from "../design/icons";
import { message } from "../dialogs";
import { openInfoOrderDialog, parseJavaInt } from "../display/dialogs";
import { groupNote, groupTitle, row, segmented, switchRow } from "../engine/controls";
import { product, t } from "../i18n";
import { el, fieldReason, focusRefused, pageHead, type GuideContext, type Step } from "./step";

/** maxAnalyzeTimeMillis <= 0 is saved as 9999 minutes. */
const UNLIMITED_SECONDS = 9999 * 60;

/** Long.parseLong; the product keeps no negative limits (Java treats them as no limit or as an
 *  immediate stop, like 0). */
function parseJavaLong(text: string): number | null {
  if (!/^[+-]?\d+$/.test(text)) return null;
  const n = BigInt(text);
  if (n < -(2n ** 63n) || n > 2n ** 63n - 1n) return null;
  return n < 0n ? 0 : Number(n);
}

/** A help button: its message names and explains the setting. */
function help(key: string, title: string, text: string): HTMLButtonElement {
  const b = el("button", "ob-help");
  b.type = "button";
  b.dataset.key = key;
  b.title = title;
  b.setAttribute("aria-label", title);
  b.append(icon("help"));
  b.onclick = () => void message(title, text);
  return b;
}

/** A typed count keyed `key`. */
function field(key: string): HTMLInputElement {
  const input = el("input");
  input.type = "text";
  input.inputMode = "numeric";
  input.dataset.key = key;
  return input;
}

/** Two long exclusive choices keyed `init.<key>`: radios one under the other on the line under the
 *  row's name. */
function longChoice(host: HTMLElement, title: string, name: string, first: [string, string], second: [string, string]): [HTMLInputElement, HTMLInputElement] {
  const r = row(host, title, "");
  r.classList.add("ob-wide");
  const rowName = r.querySelector<HTMLElement>(".ds-row-title")!;
  rowName.id = `guide-name-${name}`;
  const choices = el("span", "ob-radios");
  choices.setAttribute("role", "radiogroup");
  choices.setAttribute("aria-labelledby", rowName.id);
  const inputs = [first, second].map(([text, key]) => {
    const input = el("input");
    input.type = "radio";
    input.name = name;
    input.dataset.key = `init.${key}`;
    const label = el("label");
    label.append(input, text);
    choices.append(label);
    return input;
  });
  r.querySelector(".ds-row-control")!.replaceWith(choices);
  return [inputs[0], inputs[1]];
}

export function analysisStep(_ctx: GuideContext): Step {
  const element = el("section", "ob-page");
  const defaults = el("button", "", t("FirstUseSettings.defaultSettings"));
  defaults.type = "button";
  defaults.dataset.key = "init.defaults";
  pageHead(element, product("obAnalysisTitle"), "", defaults);
  const display = state.view!.settings.display;
  const analysis = state.view!.settings.engine.analysis;

  // 选点信息: a switch per item, then the order in its own dialog, then how the score reads.
  groupTitle(element, t("FirstUseSettings.lblSuggestionInfo"));
  const infoSwitch = (text: string, key: string, on: boolean) => {
    const input = switchRow(element, text, "", on).input;
    input.dataset.key = key;
    return input;
  };
  const showWinrate = infoSwitch(t("FirstUseSettings.chkWinrate"), "init.showWinrate", display.suggestionWinrate);
  const showPlayouts = infoSwitch(t("FirstUseSettings.chkVisits"), "init.showPlayouts", display.suggestionPlayouts);
  const showScore = infoSwitch(t("FirstUseSettings.chkScoreLead"), "init.showScore", display.suggestionScore);
  const order = el("button", "", t("FirstUseSettings.btnCustomOrder"));
  order.type = "button";
  order.dataset.key = "init.customOrder";
  // SuggestionInfoOrderSettings saves its own switches and then refreshes these (setChkSuggestionInfo).
  order.onclick = () => openInfoOrderDialog((shows) => {
    showWinrate.checked = shows.suggestionWinrate;
    showPlayouts.checked = shows.suggestionPlayouts;
    showScore.checked = shows.suggestionScore;
  });
  row(element, product("infoOrderLines"), "", order);
  const score = segmented("guide-init-score", [["scoreWithKomi", t("FirstUseSettings.rdoScoreOnBoardWithKomi")], ["scoreJustScore", t("FirstUseSettings.rdoScoreOnBoardJustScore")]], display.scoreLeadWithKomi ? "scoreWithKomi" : "scoreJustScore");
  for (const input of score.inputs) input.dataset.key = `init.${input.value}`;
  row(element, t("FirstUseSettings.lblShowScore"), "", score.el);

  groupTitle(element, product("obMouseOver"));
  const [suggestionRefresh, suggestionFrozen] = longChoice(element, t("FirstUseSettings.lblMouseOverSuggestion"), "guide-init-suggestion",
    [t("FirstUseSettings.rdoMouseOverSuggestionRefresh"), "suggestionRefresh"], [t("FirstUseSettings.rdoMouseOverSuggestionNoRefresh"), "suggestionNoRefresh"]);
  const [subRefresh, subFrozen] = longChoice(element, t("FirstUseSettings.lblMouseOverSubboard"), "guide-init-sub",
    [t("FirstUseSettings.rdoMouseOverSubboardRefresh"), "subRefresh"], [t("FirstUseSettings.rdoMouseOverSubboardNoRefresh"), "subNoRefresh"]);

  groupTitle(element, product("obLimits"), product("obLimitsNote"));
  const limitSuggestion = field("init.limitSuggestion");
  row(element, t("FirstUseSettings.lblLimitSuggestion"), "", limitSuggestion);
  const limitVariation = field("init.limitVariation");
  row(element, t("FirstUseSettings.lblLimitVariation"), "", limitVariation);

  groupTitle(element, t("FirstUseSettings.lblMaxAnalyzeTime")).append(help("init.maxTimeHelp", t("FirstUseSettings.maxAnalyzeTimeDiscribeTitile"), t("FirstUseSettings.maxAnalyzeTimeDiscribe")));
  /** A limit's switch with the field it enables before it. */
  const limit = (text: string, key: string, fieldKey: string): [HTMLInputElement, HTMLInputElement] => {
    const input = field(fieldKey);
    const box = switchRow(element, text, "", false, input).input;
    box.dataset.key = key;
    box.addEventListener("change", () => (input.disabled = !box.checked));
    return [box, input];
  };
  const [limitTime, maxTime] = limit(t("FirstUseSettings.chkLimitTime"), "init.limitTime", "init.maxTime");
  const [limitPlayout, maxPlayouts] = limit(t("FirstUseSettings.chkLimitVisits"), "init.limitPlayout", "init.maxPlayouts");

  groupTitle(element, product("obCache"));
  const cache = segmented("guide-init-cache", [["cacheEnable", t("FirstUseSettings.rdoLizzieCacheEnable")], ["cacheDisable", t("FirstUseSettings.rdoLizzieCacheDisable")]], analysis.enableLizzieCache ? "cacheEnable" : "cacheDisable");
  for (const input of cache.inputs) input.dataset.key = `init.${input.value}`;
  const cacheName = el("span", "ob-titled");
  cacheName.append(t("FirstUseSettings.lblLizzieCache"), help("init.cacheHelp", t("FirstUseSettings.lizzieCacheDiscribeTitle"), t("FirstUseSettings.lizzieCacheDiscribe")));
  row(element, cacheName, "", cache.el);
  groupNote(element, t("FirstUseSettings.lblHint"));

  // The current settings (FirstUseSettings.java:722-763).
  (display.noRefreshOnMouse ? suggestionFrozen : suggestionRefresh).checked = true;
  (display.noRefreshOnSub ? subFrozen : subRefresh).checked = true;
  limitVariation.value = String(analysis.limitBranchLength);
  limitSuggestion.value = String(analysis.limitMaxSuggestion);
  maxTime.value = String(analysis.maxAnalyzeTimeSeconds);
  maxPlayouts.value = String(analysis.limitPlayouts);
  limitTime.checked = analysis.limitTime;
  limitPlayout.checked = analysis.limitPlayout;
  maxTime.disabled = !analysis.limitTime;
  maxPlayouts.disabled = !analysis.limitPlayout;
  // Whether the time field was given any input (typing, deleting, pasting) or 加载默认设置: only
  // then is its text a limit the user chose, even when it reads as before.
  let timeEdited = false;
  maxTime.addEventListener("input", () => (timeEdited = true));

  defaults.onclick = () => {
    showPlayouts.checked = showScore.checked = showWinrate.checked = true;
    cache.inputs[0].checked = subFrozen.checked = suggestionFrozen.checked = score.inputs[1].checked = true;
    limitSuggestion.value = "10";
    limitVariation.value = "0";
    limitTime.checked = true;
    maxTime.disabled = false;
    maxTime.value = "600";
    timeEdited = true;
    limitPlayout.checked = false;
    maxPlayouts.disabled = true;
    maxPlayouts.value = "";
    for (const show of [suggestionReason, variationReason, timeReason, playoutsReason]) show(null);
  };
  // A field that does not read as a whole number keeps the page, its reason under it; a limit
  // switched off does not hold the page (its field keeps the saved value).
  const suggestionReason = fieldReason(limitSuggestion);
  const variationReason = fieldReason(limitVariation);
  const timeReason = fieldReason(maxTime);
  const playoutsReason = fieldReason(maxPlayouts);
  limitTime.addEventListener("change", () => timeReason(null));
  limitPlayout.addEventListener("change", () => playoutsReason(null));

  return {
    element,
    primary: () => ({ label: product("obNext"), enabled: true }),
    async commit() {
      const now = state.view;
      if (!now) return false;
      // A limit's field must read when its box is checked; otherwise a bad value keeps the setting.
      const variation = parseJavaInt(limitVariation.value);
      const suggestions = parseJavaInt(limitSuggestion.value);
      const time = parseJavaInt(maxTime.value);
      const playouts = parseJavaLong(maxPlayouts.value);
      const refused: [boolean, (reason: string | null) => void, HTMLInputElement][] = [
        [suggestions === null, suggestionReason, limitSuggestion],
        [variation === null, variationReason, limitVariation],
        [limitTime.checked && time === null, timeReason, maxTime],
        [limitPlayout.checked && playouts === null, playoutsReason, maxPlayouts],
      ];
      for (const [bad, show] of refused) show(bad ? product("obNeedWholeNumber") : null);
      const firstBad = refused.find(([bad]) => bad);
      if (firstBad) {
        focusRefused(firstBad[2]);
        return false;
      }
      if (variation === null || suggestions === null) return false;
      // The time limit as saved stays when its field was given no input: a saved 0 (kept by the
      // toolbar and 综合设置) is not an analysis change. A limit of 0 or less entered in the field,
      // even the same 0 typed again, means 9999 minutes (FirstUseSettings.java:656-658).
      const savedSeconds = now.settings.engine.analysis.maxAnalyzeTimeSeconds;
      const seconds = time === null || !timeEdited ? savedSeconds : time <= 0 ? UNLIMITED_SECONDS : time;
      const nextDisplay: DisplaySettings = {
        ...now.settings.display,
        suggestionWinrate: showWinrate.checked,
        suggestionPlayouts: showPlayouts.checked,
        suggestionScore: showScore.checked,
        noRefreshOnMouse: suggestionFrozen.checked,
        noRefreshOnSub: subFrozen.checked,
        scoreLeadWithKomi: score.value() === "scoreWithKomi",
      };
      const nextAnalysis: AnalysisSettings = {
        ...now.settings.engine.analysis,
        limitTime: limitTime.checked,
        limitPlayout: limitPlayout.checked,
        maxAnalyzeTimeSeconds: seconds,
        limitPlayouts: playouts ?? now.settings.engine.analysis.limitPlayouts,
        enableLizzieCache: cache.value() === "cacheEnable",
        limitMaxSuggestion: Math.max(0, suggestions),
        limitBranchLength: Math.max(0, variation),
      };
      // One command, admitted or refused as a whole; a refusal (shown by `run`) keeps the page.
      const result = await run({ type: "SaveInitSettings", display: nextDisplay, analysis: nextAnalysis });
      return result?.type === "Done" || result?.type === "Unchanged";
    },
  };
}
