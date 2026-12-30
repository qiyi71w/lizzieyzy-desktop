// 胜率图: the items of 显示 > 胜率图设置 (显示胜率/目数曲线, 单曲线模式使用面积填充, 显示柱状失误条,
// 显示鼠标悬停信息, 设置初始目数差最大值) and 胜率(目数)视角, over a sample game the workbench's graph
// painter draws with the page's choices. 下一步 saves them (SetDisplaySettings).
import { run, state } from "../app";
import type { DisplaySettings, HistoryPoint, ImportTarget, TreeNodeView } from "../contract/generated";
import { stepper } from "../design/stepper";
import { groupTitle, row, segmented, switchRow, type Segmented } from "../engine/controls";
import { graphLineColors, paintGraph } from "../analysis/graph";
import { product, t } from "../i18n";
import { javaDouble, parseJavaDouble } from "../workbench/paint";
import { el, fieldReason, focusRefused, importedTag, pageHead, trackImportedChoice, type GuideContext, type Step } from "./step";

/** Where the graph is changed later, as the menus name it. */
export function graphPath(): string {
  return `${t("Menu.viewMenu")} > ${t("Menu.winrateGraphSettings")}`;
}

const MOVES = 150;
const CURRENT = 118;

/** A sample game of MOVES moves: an even opening, White's mistake around move 58, Black's slip near
 *  98, every move searched. */
function sampleGame(): { nodes: Map<number, TreeNodeView>; history: Map<number, HistoryPoint> } {
  const nodes = new Map<number, TreeNodeView>();
  const history = new Map<number, HistoryPoint>();
  for (let n = 0; n <= MOVES; n++) {
    nodes.set(n, { id: n, parent: n ? n - 1 : null, children: n < MOVES ? [n + 1] : [], kind: n === 0 ? "Root" : n % 2 ? "Black" : "White", pass: false, move_number: n, has_comment: false });
  }
  let p = 0.5;
  for (let n = 1; n <= MOVES; n++) {
    const drift = n < 55 ? Math.sin(n / 7) * 0.012 : n < 62 ? 0.045 : n > 96 && n < 101 ? -0.05 : 0.004;
    p = Math.min(0.97, Math.max(0.05, p + drift + Math.sin(n * 1.7) * 0.006));
    const black = { winrate: p * 100, score_lead: (p - 0.5) * 34 };
    const toPlay = n % 2 ? "White" : "Black";
    const mover = toPlay === "Black" ? { winrate: 100 - black.winrate, score_lead: -black.score_lead } : black;
    history.set(n, {
      node: n, move_number: n, to_play: toPlay, visits: 800,
      winrate: toPlay === "Black" ? black.winrate : 100 - black.winrate,
      score_lead: toPlay === "Black" ? black.score_lead : -black.score_lead,
      black, as_candidate: { ...mover, shown: black, side_to_move: mover }, score_stdev: null, draw_rate: null,
    });
  }
  return { nodes, history };
}

export function graphStep(ctx: GuideContext): Step {
  const element = el("section", "ob-page");
  pageHead(element, product("obGraphTitle"), product("obGraphLead", graphPath()));
  const d = state.view!.settings.display;
  const card = el("div", "ob-graph");
  // The curves' names above the sample (the sample draws none of its own), as the shown lines are.
  const legend = el("div", "ob-graph-legend");
  legend.dataset.key = "guide.graph.legend";
  // Each swatch takes its curve's colour as the sample paints it (graphLineColors).
  const legendItem = (name: string) => {
    const item = el("span", "", name);
    const swatch = el("i", "ob-graph-swatch");
    item.prepend(swatch);
    legend.append(item);
    return { item, swatch };
  };
  const winrateName = legendItem(t("WinrateGraph.legendWinrate"));
  const scoreName = legendItem(t("WinrateGraph.legendScoreLead"));
  const canvas = el("canvas");
  canvas.dataset.key = "guide.graph.sample";
  canvas.setAttribute("role", "img");
  canvas.setAttribute("aria-label", product("obGraphSample"));
  card.append(legend, canvas);
  element.append(card);

  groupTitle(element, product("obCurves"));
  const lineChoice = d.winrateLine && d.scoreLeadLine ? "both" : d.scoreLeadLine ? "score" : "winrate";
  const lines = segmented("guide-graph-lines", [["winrate", t("Menu.showWinRateOrScoreLeadLine.winrate")], ["score", t("Menu.showWinRateOrScoreLeadLine.scoreLead")], ["both", t("Menu.showWinRateOrScoreLeadLine.both")]], lineChoice);
  for (const input of lines.inputs) input.dataset.key = `guide.graph.lines.${input.value}`;
  const badges: (() => void)[] = [];
  const tagged = (control: Segmented<string>, target: ImportTarget) => {
    if (!ctx.importedTo(target)) return control.el;
    const original = control.value();
    const both = el("span", "ob-tags");
    const badge = importedTag();
    both.append(badge, control.el);
    badges.push(trackImportedChoice(control.el, badge, () => control.value() === original && ctx.importedTo(target)));
    return both;
  };
  row(element, t("Menu.showWinRateOrScoreLeadLine"), "", tagged(lines, "WinrateGraph"));
  const fill = switchRow(element, t("Menu.showWinrateGraphFill"), product("obFillSub"), d.winrateGraphFill);
  fill.input.dataset.key = "guide.graph.fill";
  const blunder = switchRow(element, t("Menu.showBlunderBar"), product("obBlunderSub"), d.blunderBar);
  blunder.input.dataset.key = "guide.graph.blunderBar";
  const hover = switchRow(element, t("Menu.showMouseOverWinrateGraph"), product("obHoverSub"), d.mouseOverWinrateGraph);
  hover.input.dataset.key = "guide.graph.hover";
  const scale = el("input");
  scale.type = "number";
  scale.min = "1";
  scale.step = "1";
  scale.value = javaDouble(Math.abs(d.initialMaxScoreLead));
  scale.dataset.key = "guide.graph.scoreScale";
  row(element, t("Menu.initialMaxScoreLead"), product("settingsScoreScaleSub"), stepper(scale), product("unitPoints"));
  const scaleReason = fieldReason(scale);
  groupTitle(element, product("obPerspective"));
  const perspective = segmented("guide-graph-perspective", [["black", t("FirstUseSettings.rdoAlwaysBlack")], ["alternate", t("FirstUseSettings.rdoAlternately")]], d.winrateAlwaysBlack ? "black" : "alternate");
  for (const input of perspective.inputs) input.dataset.key = `guide.graph.perspective.${input.value}`;
  row(element, t("FirstUseSettings.lblWinratePerspective"), product("obPerspectiveSub"), tagged(perspective, "WinrateAlwaysBlack"));

  /** The page's choices over the display settings `base`; null while 初始目数差 reads as no number. */
  const draft = (base: DisplaySettings): DisplaySettings | null => {
    const max = parseJavaDouble(scale.value);
    if (max === null) return null;
    const shown = lines.value();
    return {
      ...base,
      winrateLine: shown !== "score",
      scoreLeadLine: shown !== "winrate",
      winrateGraphFill: fill.input.checked,
      blunderBar: blunder.input.checked,
      mouseOverWinrateGraph: hover.input.checked,
      initialMaxScoreLead: Math.abs(max),
      winrateAlwaysBlack: perspective.value() === "black",
    };
  };
  const game = sampleGame();
  const paint = () => {
    const base = state.view?.settings.display;
    const display = base && (draft(base) ?? base);
    if (!display || !canvas.isConnected) return;
    const w = canvas.clientWidth, h = canvas.clientHeight;
    if (!w || !h) return;
    const dpr = window.devicePixelRatio || 1;
    canvas.width = Math.round(w * dpr);
    canvas.height = Math.round(h * dpr);
    const g = canvas.getContext("2d")!;
    g.setTransform(dpr, 0, 0, dpr, 0, 0);
    paintGraph(g, { x: 0, y: 0, w, h }, { ...game, current: CURRENT, end: MOVES, display, hover: null, suppressed: false, engineGame: null, panelShown: false, legend: false });
    const colors = graphLineColors();
    winrateName.swatch.style.background = colors.winrate;
    scoreName.swatch.style.background = colors.score;
    winrateName.item.hidden = !display.winrateLine;
    scoreName.item.hidden = !display.scoreLeadLine;
  };
  element.addEventListener("input", paint);
  element.addEventListener("change", paint);
  return {
    element,
    shown() {
      for (const sync of badges) sync();
      requestAnimationFrame(paint);
    },
    primary: () => ({ label: product("obNext"), enabled: true }),
    async commit() {
      const base = state.view?.settings.display;
      if (!base) return false;
      const next = draft(base);
      if (!next) { scaleReason(product("obNeedNumber")); focusRefused(scale); return false; }
      if (JSON.stringify(next) === JSON.stringify(base)) return true;
      const result = await run({ type: "SetDisplaySettings", settings: next });
      return !!result && result.type !== "Refused";
    },
  };
}
