// 导入设置: the LizzieYzy Next import of Help > 从 LizzieYzy Next 导入设置 inside the guide. The
// folder found (or chosen with 更改…) is previewed at once (mockup 03): 将导入, what comes over by
// kind with a short summary each, then the import dialog's own content in its guide form
// (javaImport.ts previewParts: 需要留意, then credentials, program folder, replacements and saved
// games under 需要确认, the engine table folded under 引擎明细); 导入 applies it and the report
// (reportParts, as the dialog shows it) takes the page, the main button turning into 下一步.
import { run, state } from "../app";
import type { ImportPreviewView, ImportReportView, ImportTarget, WorkbenchView } from "../contract/generated";
import { groupTitle, row } from "../engine/controls";
import { product } from "../i18n";
import { failureText, guideEngineImport, previewParts, reportParts, targetLabel, type PreviewParts } from "../javaImport";
import type { ImportAction } from "../javaEngineSelection";
import type { ImportChoices } from "../javaImportChoices";
import { resourceCommand } from "../setup/dialog";
import { tagged } from "../setup/card";
import { folderBlock, folderHeld } from "./place";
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
  const place = folderBlock(ctx);
  const form = el("div"), body = el("div", "java-import ob-import");
  form.append(body);
  element.append(place.element, form);
  let action: ImportAction | null = null;
  const closing = new AbortController();
  let started = false, importing = false, done = false;
  const update = (view: WorkbenchView) => {
    place.update(view, done ? "imported" : importing ? "importing" : undefined);
    form.inert = !!action && folderHeld() && !importing;
  };
  if (state.view) update(state.view);
  return {
    element,
    update,
    shown() {
      place.shown();
      if (started) return;
      started = true;
      guideEngineImport(body, {
        settings: () => ctx.openEngineSettings("engines"),
        resources: () => resourceCommand({ type: "OpenResourceFolder" }),
      }, closing.signal, next => {
        action = next;
        if (!next) {
          done = true;
          if (state.view) update(state.view);
          place.shown();
          ctx.markImported();
        }
        ctx.refresh();
      });
    },
    dispose: () => closing.abort(),
    primary: () => !action ? { label: product("obNext"), enabled: started }
      : folderHeld() && !action.stop ? { ...action, enabled: false } : action,
    async commit() {
      if (!action) return true;
      importing = true;
      if (state.view) update(state.view);
      try {
        await action.perform();
      } finally {
        importing = false;
        if (state.view) update(state.view);
      }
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
  const place = folderBlock(ctx);
  const error = el("p", "java-import-error");
  error.setAttribute("role", "alert");
  const form = el("div"), body = el("div", "java-import ob-import");
  form.append(error, body);
  element.append(place.element, form);
  let parts: PreviewParts | null = null;
  /** What was chosen in the last preview of `folder`. */
  let chosen: ImportChoices | null = null;
  let done = false, importing = false;
  /** The program folder given in the preview. */
  let program: string | null = null;
  /** The 引擎与棋谱文件夹 the preview was asked for; null when one is still to be asked for. */
  let previewed: string | null = null;
  let requests = 0;

  const drawFolder = () => {
    path.textContent = folder || product("obImportNoFolder");
    change.textContent = folder ? product("obImportChange") : product("obImportChoose");
  };
  const show = (p: ImportPreviewView, before: ImportChoices | null) => {
    body.replaceChildren();
    summary(body, p);
    parts = previewParts(body, p, folder, (next, choices) => {
      program = next.program_dir_refused ?? next.program_dir;
      show(next, choices);
    }, () => ctx.refresh(), true, before);
    ctx.refresh();
  };
  const preview = async (at: string) => {
    // Another location can come before this one's preview: the choices outlast a page without one.
    if (parts) chosen = parts.choices();
    const request = ++requests;
    previewed = at;
    error.textContent = "";
    parts = null;
    body.replaceChildren();
    ctx.refresh();
    const r = await run({ type: "PreviewJavaImport", config_dir: folder, program_dir: program }, undefined,
      (key) => key === "product.importStale" || key === "product.folderSwitching" || key === "product.folderUnavailable");
    if (request !== requests) return;
    if (r?.type === "JavaImportFailed") error.textContent = failureText(r.failure);
    else if (r?.type === "JavaImportPreview") show(r.preview, chosen);
    // The folder went or moves meanwhile: its row says so, and the preview follows once it is there.
    else if (folderHeld()) previewed = null;
    else if (r?.type === "Refused") error.textContent = product("importStale");
  };
  /** Previews `folder` for the 引擎与棋谱文件夹 in use: where the files go and the space they need
   *  depend on it. */
  const follow = () => {
    const at = state.view?.folder;
    if (!at || done || importing || !element.isConnected) return;
    form.inert = folderHeld();
    if (at.problem) previewed = null;
    if (folder && at.path !== null && !folderHeld() && previewed !== at.path) void preview(at.path);
  };
  const update = (view: WorkbenchView) => {
    place.update(view, done ? "imported" : importing ? "importing" : undefined);
    change.disabled = importing;
    follow();
  };
  change.onclick = async () => {
    const r = await run({ type: "ChooseJavaFolder", program: false });
    if (r?.type !== "FolderChosen") return;
    if (r.path !== folder) {
      // Other settings: nothing chosen for the last ones applies, nor does a preview still to come.
      folder = r.path;
      program = chosen = parts = null;
      requests++;
      body.replaceChildren();
      ctx.refresh();
    }
    previewed = null;
    drawFolder();
    follow();
  };
  drawFolder();
  if (state.view) place.update(state.view);

  return {
    element,
    update,
    shown() {
      place.shown();
      follow();
    },
    primary: () => done ? { label: product("obNext"), enabled: true } : { label: product("importDo"), enabled: !!parts?.ready() && !folderHeld() },
    async commit() {
      if (done) return true;
      importing = true;
      if (state.view) update(state.view);
      let report: ImportReportView | null | undefined;
      try {
        report = await parts?.apply();
      } finally {
        importing = false;
        if (state.view) update(state.view);
      }
      if (!report) return false;
      done = true;
      if (state.view) update(state.view);
      place.shown();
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
