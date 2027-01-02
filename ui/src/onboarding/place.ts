// The 引擎与棋谱文件夹 on 导入设置 and 引擎, before anything is put into it: where it is and the space
// left on its disk. While it is empty another place or an existing folder can take over here, asked
// and checked as on 引擎设置's 存放位置 page (setup/location.ts); with content, and on the import's
// report, that page changes it.
import { run, state } from "../app";
import type { FolderView, WorkbenchView } from "../contract/generated";
import { groupTitle, row } from "../engine/controls";
import { product, t } from "../i18n";
import { folderChanging, resourceView } from "../setup/dialog";
import { changeFolder, folderPlace, type FolderChange } from "../setup/location";
import { endText, phaseText, problemText } from "../setup/locationText";
import { action, size } from "../setup/setupText";
import { downloadRunning } from "./download";
import { el, type GuideContext } from "./step";

/** Nothing can be put into the folder now: its location is changing, or it cannot be used. */
export function folderHeld(): boolean {
  return folderChanging() || !!state.view?.folder.problem;
}

/** The task that has to end before the location can change, by its name. */
function inTheWay(importing: boolean): string | null {
  const kind = resourceView()?.task?.kind;
  if (importing || kind === "import") return "taskImport";
  if (downloadRunning() || kind === "download") return "taskDownload";
  return kind && kind !== "inspect" ? "taskEngineCheck" : null;
}

export interface FolderBlock {
  element: HTMLElement;
  /** `own`: the page's own import is under way, or done (the location is then only shown). */
  update(view: WorkbenchView, own?: "importing" | "imported"): void;
  /** The page is shown: what the folder holds may have changed since. */
  shown(): void;
}

export function folderBlock(ctx: GuideContext): FolderBlock {
  const element = el("div", "ob-place");
  /** An earlier change's end is not this page's. */
  const before = state.view?.folder.outcome?.id ?? 0;
  let drawn = "", measuredAfter = resourceView()?.lastOutcome?.task;
  let progress: HTMLElement | null = null;
  /** The control last used here, which gets the focus back once it is drawn again. */
  let used = "";
  element.tabIndex = -1;

  const measure = () => { if (!state.view?.folder.task) void run({ type: "Folder", op: { type: "Measure" } }); };
  const change = (key: string, text: string, kind: FolderChange, waits: string | null) => {
    const button = action(key, text, () => changeFolder(kind), !waits);
    if (waits) button.title = `${product("folderBusy")} ${product(waits)}`;
    return button;
  };

  function draw(folder: FolderView, waits: string | null, imported: boolean): void {
    const { problem, task } = folder, portable = folder.place === "Portable";
    const note = (text: string, page = false) => {
      const line = el("p", "ds-note", text);
      if (page) {
        const link = el("button", "ds-link", product("obOpenEngineSettings", t("AutoSetup.navLocation")));
        link.type = "button";
        link.dataset.key = "guide.location.page";
        link.onclick = () => void ctx.openEngineSettings("location");
        line.append(" ", link);
      }
      element.append(line);
      return line;
    };
    progress = null;
    element.replaceChildren();
    groupTitle(element, product("folderTitle"));
    const [label, path] = folderPlace(folder), place = el("span", "ob-path", path);
    place.dataset.key = "guide.location.path";
    const controls: HTMLElement[] = [];
    if (task) {
      // Nothing is left to cancel while the old folder is removed.
      if (task.phase !== "Removing") controls.push(action("guide.location.cancel", product("cancel"), () => run({ type: "Folder", op: { type: "Cancel" } }), task.phase !== "Cancelling"));
    } else if (folder.empty && !problem && !portable && !folder.no_locks && !imported) {
      controls.push(change("guide.location.change", product("folderChange"), "New", waits), change("guide.location.existing", product("folderUseExisting"), "Existing", waits));
      if (folder.place === "Chosen") controls.push(change("guide.location.default", product("folderUseDefault"), "Default", waits));
    }
    const free = folder.free === null && folder.empty === null ? product("folderMeasuring") : size(folder.free);
    const line = row(element, place, !problem ? product("obPlaceFree", free) : folder.path === null ? label : "", ...controls);
    line.classList.add("ob-folder");
    if (!problem) line.querySelector<HTMLElement>(".ds-row-sub")!.dataset.key = "guide.location.free";
    if (task) {
      progress = note(phaseText(task));
      progress.dataset.key = "guide.location.progress";
      progress.setAttribute("role", "status");
      return;
    }
    if (problem) {
      const why = note(problemText(problem));
      why.classList.add("setup-warning");
      why.dataset.key = "guide.location.problem";
      why.setAttribute("role", "status");
      note(product("problemEffect"), true);
    } else if (portable) note(product("folderPortable"));
    else if (folder.no_locks) note(product("folderCannot", product("folderNoLocks", folder.no_locks)));
    else if (folder.empty === false) note(product("obPlaceContent"), true);
    else if (imported) note(product("obPlaceElsewhere"), true);
    else if (folder.empty) note(product("folderChangeEmpty"));
    if (folder.outcome && folder.outcome.id > before && folder.outcome.end.type === "Cancelled") note(endText(folder.outcome.end)).setAttribute("role", "status");
  }

  return {
    element,
    shown: measure,
    update({ folder }, own) {
      const ended = resourceView()?.lastOutcome?.task;
      if (ended !== measuredAfter) {
        measuredAfter = ended;
        if (element.isConnected) measure();
      }
      const waits = inTheWay(own === "importing"), imported = own === "imported";
      // Not on each copied file: a press on 取消 would be lost.
      const shape = JSON.stringify([{ ...folder, used: null, left: null, task: folder.task?.phase }, waits, imported]);
      if (shape === drawn) {
        if (progress && folder.task) progress.textContent = phaseText(folder.task);
        return;
      }
      drawn = shape;
      const at = document.activeElement as HTMLElement | null, inside = element.contains(at);
      if (inside && at?.dataset.key && at.dataset.key !== "guide.location.cancel") used = at.dataset.key;
      draw(folder, waits, imported);
      if (!inside) return;
      // While it is measured there is no control: the block keeps the focus, which would go to the
      // main button.
      const control = (key: string) => element.querySelector<HTMLElement>(`[data-key="${CSS.escape(key)}"]:not(:disabled)`);
      (control(used) ?? control("guide.location.cancel") ?? control("guide.location.change") ?? control("guide.location.page") ?? element).focus();
    },
  };
}
