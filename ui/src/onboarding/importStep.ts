// 导入设置: the LizzieYzy Next import of Help > 从 LizzieYzy Next 导入设置 inside the guide. The
// folder found (or chosen with 更改…) is previewed at once (mockup 03): 将导入, what comes over by
// kind with a short summary each, then the import dialog's own content in its guide form
// (javaImport.ts previewParts: 需要留意, then credentials, program folder, replacements and saved
// games under 需要确认, the engine table folded under 引擎明细); 导入 applies it and the report
// (reportParts, as the dialog shows it) takes the page, the main button turning into 下一步.
import { run, state } from "../app";
import type { ImportPreviewView, ImportTarget } from "../contract/generated";
import { groupTitle, row } from "../engine/controls";
import { product } from "../i18n";
import { failureText, guideEngineImport, previewParts, reportParts, targetLabel, type PreviewParts } from "../javaImport";
import type { ImportAction } from "../javaEngineSelection";
import { resourceCommand } from "../setup/dialog";
import { tagged } from "../setup/card";
import { el, pageHead, type GuideContext, type Step } from "./step";
import "../javaImport.css";

/** The kinds 将导入 sums the imported settings up by, in their order; the rest are 其他. */
const KINDS: [string, readonly ImportTarget[]][] = [
  ["obKindLooks", ["Appearance", "Themes"]],
  ["obKindRules", ["KataRules", "AutoLoadKataRules"]],
  ["obKindGraph", ["WinrateGraph", "WinrateAlwaysBlack"]],
  ["obKindAnalysis", ["AnalysisInterval", "LimitTime", "MaxAnalyzeTime", "LimitPlayout", "LimitPlayouts", "LimitMaxSuggestion", "LimitBranchLength", "LizzieCache",
    "ScoreLeadWithKomi", "Suggestions", "NextMoves", "SubBoard", "Coordinates", "NamesOnBoard", "MoveNumbers", "VariationTree", "MoveRank", "PureNetwork", "KataEstimate"]],
];
/** A kind's summary lists this many of its settings, then how many there are in all. */
const NAMED = 3;

/** 将导入: a row a kind (外观, 引擎, 规则, 胜率图设置, 分析与显示, 其他) of what the preview takes over,
 *  with what it is (the engines by name, the default marked; the other kinds by their settings). */
function summary(host: HTMLElement, p: ImportPreviewView): void {
  const imported = p.items.filter((i) => i.status === "Imported" && i.target);
  const engines = p.engines.filter((e) => e.status === "Imported");
  const rows: [string, string][] = [];
  const named = (items: typeof imported) => {
    const labels = [...new Set(items.map((i) => targetLabel(i.target!)))];
    const shown = labels.slice(0, NAMED).join(product("obWordSep"));
    return labels.length > NAMED ? product("obKindMore", shown, items.length) : shown;
  };
  const kinds = KINDS.map(([key, targets]) => [key, imported.filter((i) => targets.includes(i.target!))] as const);
  const [looks, ...rest] = kinds;
  if (looks[1].length) rows.push([looks[0], named(looks[1])]);
  if (engines.length) {
    const names = engines.map((e) => e.is_default ? product("obKindDefault", e.name) : e.name).join(product("obWordSep"));
    rows.push(["obKindEngines", product("obKindEnginesSum", engines.length, names)]);
  }
  for (const [key, items] of rest) if (items.length) rows.push([key, named(items)]);
  const known = new Set(KINDS.flatMap(([, targets]) => targets).concat("Engines"));
  const other = imported.filter((i) => !known.has(i.target!));
  if (other.length) rows.push(["obKindOther", named(other)]);
  if (!rows.length) return;
  groupTitle(host, product("obImportWill"));
  for (const [key, sub] of rows) {
    row(host, product(key), sub, tagged(el("span", "", product("importDo")), "ready")).dataset.key = `guide.import.kind.${key.slice("obKind".length).toLowerCase()}`;
  }
}

/** Reuse the Help form, with the guide's fixed footer and its own settings layer. */
function enginesStep(ctx: GuideContext): Step {
  const element = el("section", "ob-page");
  pageHead(element, product("jei_only"));
  const body = el("div", "java-import ob-import");
  element.append(body);
  let action: ImportAction | null = null;
  const closing = new AbortController();
  let started = false;
  return {
    element,
    shown() {
      if (started) return;
      started = true;
      guideEngineImport(body, {
        settings: () => ctx.openEngineSettings("engines"),
        resources: () => resourceCommand({ type: "OpenResourceFolder" }),
      }, closing.signal, next => {
        action = next;
        if (!next) ctx.markImported();
        ctx.refresh();
      });
    },
    dispose: () => closing.abort(),
    primary: () => action ?? { label: product("obNext"), enabled: started },
    async commit() {
      if (!action) return true;
      await action.perform();
      if (!action) element.scrollIntoView({ block: "start" });
      return false;
    },
  };
}

export function importStep(ctx: GuideContext): Step {
  if (ctx.importChoice() === "Engines") return enginesStep(ctx);
  const element = el("section", "ob-page");
  const lead = pageHead(element, product("obImportTitle"), product("obImportLead"));
  groupTitle(element, product("obImportFolder"));
  let folder = state.view?.java_import.candidates[0] ?? "";
  const path = el("span", "ob-path");
  const change = el("button", "", "");
  change.type = "button";
  change.dataset.key = "guide.import.folder";
  const folderRow = row(element, path, product("obImportFolderSub"), change);
  folderRow.classList.add("ob-folder");
  const error = el("p", "java-import-error");
  error.setAttribute("role", "alert");
  const body = el("div", "java-import ob-import");
  element.append(error, body);
  let parts: PreviewParts | null = null;
  let done = false;

  const drawFolder = () => {
    path.textContent = folder || product("obImportNoFolder");
    change.textContent = folder ? product("obImportChange") : product("obImportChoose");
  };
  const show = (p: ImportPreviewView, copy = true) => {
    body.replaceChildren();
    summary(body, p);
    parts = previewParts(body, p, folder, show, () => ctx.refresh(), true, copy);
    ctx.refresh();
  };
  // Clears the page and previews `folder`. It does not redraw the footer itself: it first runs while
  // the guide is still building this page, when the footer cannot ask the page yet.
  const preview = async () => {
    error.textContent = "";
    parts = null;
    body.replaceChildren();
    if (!folder) return;
    const r = await run({ type: "PreviewJavaImport", config_dir: folder, program_dir: null });
    if (r?.type === "JavaImportFailed") error.textContent = failureText(r.failure);
    else if (r?.type === "JavaImportPreview") show(r.preview);
  };
  change.onclick = async () => {
    const r = await run({ type: "ChooseJavaFolder", program: false });
    if (r?.type !== "FolderChosen") return;
    folder = r.path;
    drawFolder();
    const previewed = preview();
    ctx.refresh();
    await previewed;
  };
  drawFolder();
  void preview();

  return {
    element,
    primary: () => done ? { label: product("obNext"), enabled: true } : { label: product("importDo"), enabled: !!parts?.ready() },
    async commit() {
      if (done) return true;
      const report = await parts?.apply();
      if (!report) return false;
      done = true;
      // The report takes the page; the folder can no longer change.
      folderRow.hidden = true;
      element.querySelector(".ds-group-title")?.remove();
      lead.hidden = true;
      body.replaceChildren();
      reportParts(body, report);
      ctx.markImported();
      return false;
    },
  };
}
