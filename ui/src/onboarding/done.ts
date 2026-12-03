// 完成: what each step leaves set and where to change it later; the engine's line follows a
// download still running (and says closing the window does not stop it) or the reason it failed.
// 开始使用 ends the guide as finished.
import { state } from "../app";
import type { WorkbenchView } from "../contract/generated";
import { product, t } from "../i18n";
import { downloadState } from "./download";
import { defaultEngine, engineSettingsPath } from "./engine";
import { graphPath } from "./graph";
import { reopenPath } from "./guide";
import { boardSummary } from "./looks";
import { rulesPath, rulesSummary, savedRules } from "./rules";
import { el, pageHead, type GuideContext, type Step } from "./step";

const join = (parts: string[], sep: string) => parts.filter(Boolean).join(product(sep));

/** The engine's line: the download's progress or failure, else the default engine. */
function engineLine(view: WorkbenchView): string {
  const chain = downloadState();
  if (chain && chain.phase === "failed") return `${product("obDownloadFailed", chain.reason)}\n${product("obDownloadRetry", engineSettingsPath())}`;
  if (chain && chain.phase !== "done") return product("obDownloadRunning", chain.packageName, chain.modelName);
  const engines = view.settings.engine.engines;
  return engines[defaultEngine(engines) ?? -1]?.name ?? product("obNoEngine");
}

function graphLine(view: WorkbenchView): string {
  const d = view.settings.display;
  const lines = d.winrateLine && d.scoreLeadLine ? "obLinesBoth" : d.scoreLeadLine ? "obLinesScore" : "obLinesWinrate";
  const perspective = product("obSumPerspective", t(d.winrateAlwaysBlack ? "FirstUseSettings.rdoAlwaysBlack" : "FirstUseSettings.rdoAlternately"));
  return join([product(lines), d.winrateGraphFill ? product("obSumFill") : "", d.blunderBar ? t("Menu.showBlunderBar") : "", d.mouseOverWinrateGraph ? product("obSumHover") : "", perspective], "obListSep");
}

function analysisLine(view: WorkbenchView): string {
  const d = view.settings.display, a = view.settings.engine.analysis;
  const shows = [d.suggestionWinrate && t("FirstUseSettings.chkWinrate"), d.suggestionPlayouts && t("FirstUseSettings.chkVisits"), d.suggestionScore && t("FirstUseSettings.chkScoreLead")].filter((s): s is string => !!s);
  // A saved time limit of 0 (or less) is 9999 minutes (docs/analysis.md, analysis.ts UNLIMITED_SECONDS).
  const time = a.maxAnalyzeTimeSeconds > 0 ? product("obSumTime", a.maxAnalyzeTimeSeconds) : product("obSumTimeMinutes", 9999);
  const limits = [a.limitTime ? time : "", a.limitPlayout ? product("obSumVisits", a.limitPlayouts) : ""].filter(Boolean);
  return join([
    shows.length ? product("obSumShows", shows.join(product("obWordSep"))) : product("obSumShowsNone"),
    limits.length ? limits.join(product("obListSep")) : product("obSumNoLimit"),
    a.limitMaxSuggestion > 0 ? product("obSumCount", a.limitMaxSuggestion) : product("obSumCountAll"),
  ], "obPartSep");
}

export function doneStep(ctx: GuideContext): Step {
  const element = el("section", "ob-page");
  pageHead(element, product("obDoneTitle"), product("obDoneLead", reopenPath()));
  const summary = el("div", "ob-summary");
  summary.dataset.key = "guide.summary";
  element.append(summary);
  let generation = 0;
  const draw = async () => {
    const view = state.view;
    if (!view) return;
    const mine = ++generation;
    const [rules, board] = await Promise.all([savedRules(), boardSummary(view)]);
    if (mine !== generation) return;
    const a = view.settings.appearance, theme = view.settings.theme;
    const looks = `${t("Menu.viewMenu")} > ${t("Menu.appearanceTheme")}${product("obPartSep")}${t("Menu.settings")} > ${t("Menu.theme")}`;
    const items: [string, string, string, string][] = [
      ["engine", product("obStepEngine"), engineLine(view), engineSettingsPath()],
      ["rules", product("obStepRules"), rulesSummary(rules), rulesPath()],
      ["interface", product("obStepInterface"), product("obSumInterface", t(`Menu.appearanceMode${a.mode}`), product(`ui${a.lightInterface}`), product(`ui${a.darkInterface}`)), looks],
      ["board", product("obStepBoard"), join([product("obSumBoard", board.board, board.stones), join([a.enhancedStones ? product("themeDepth") : "", theme.showStoneShadow ? product("obSumShadow", theme.shadowSize) : product("obSumNoShadow")], "obListSep")], "obPartSep"), `${t("Menu.settings")} > ${t("Menu.theme")}`],
      ["graph", product("obStepGraph"), graphLine(view), graphPath()],
      ["analysis", product("obStepAnalysis"), analysisLine(view), `${t("Menu.settings")} > ${t("Menu.comprehensiveSettings")}`],
    ];
    summary.replaceChildren();
    for (const [key, name, value, where] of items) {
      const line = el("div", "ds-row");
      line.dataset.key = `guide.summary.${key}`;
      const text = el("span", "ds-row-text");
      text.append(el("span", "ds-row-title", name));
      const end = el("span", "ds-row-control ob-summary-value");
      end.append(el("span", "", value), el("span", "ob-where", where));
      line.append(text, end);
      summary.append(line);
    }
  };
  let drawnFor = "";
  return {
    element,
    shown: () => { drawnFor = ""; void draw(); },
    update(view) {
      const chain = downloadState();
      const sig = JSON.stringify([view.settings.engine, view.settings.display, view.settings.appearance, view.settings.theme, chain?.phase, chain?.reason]);
      if (sig === drawnFor || !element.isConnected) return;
      drawnFor = sig;
      void draw();
    },
    primary: () => ({ label: ctx.reopen ? product("close") : product("obStart"), enabled: true }),
    commit: async () => true,
  };
}
