// 导入设置: the LizzieYzy Next import of Help > 从 LizzieYzy Next 导入设置 inside the guide. The
// folder found (or chosen with 更改…) is previewed at once with the import dialog's own content
// (javaImport.ts previewParts: engines, credentials, program folder, replacements, item lists);
// 导入 applies it and the report (reportParts) takes the page, the main button turning into 下一步.
import { run, state } from "../app";
import type { ImportPreviewView } from "../contract/generated";
import { groupTitle, row } from "../engine/controls";
import { product } from "../i18n";
import { failureText, previewParts, reportParts, type PreviewParts } from "../javaImport";
import { el, pageHead, type GuideContext, type Step } from "./step";
import "../javaImport.css";

export function importStep(ctx: GuideContext): Step {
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
  const show = (p: ImportPreviewView) => {
    body.replaceChildren();
    parts = previewParts(body, p, folder, show, () => ctx.refresh());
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
