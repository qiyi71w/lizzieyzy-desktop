// 存放位置: where the 引擎与棋谱文件夹 is and how full it is, another location for it (planned by the
// core, confirmed here, carried out while the program runs), and what to do while it cannot be used.
import { registerViewHandler, run, state } from "../app";
import type { FolderChoice, FolderPlanView, FolderRefusal, FolderView, WorkbenchView } from "../contract/generated";
import { ask, message } from "../dialogs";
import { product, t } from "../i18n";
import { itemList } from "../portableNotCopied";
import type { SetupCard } from "./card";
import { resourceCommand, setupBusy, setupStatus } from "./dialog";
import { endText, phaseText, problemText, refusalText, settingName } from "./locationText";
import { action, actions, node, row, section, size } from "./setupText";

/** Where the user wants the folder: a new one in a place to choose (or the one found there), an
 *  existing one to choose, or the default place. */
export type FolderChange = FolderChoice["type"];

async function showRefusal(refusal: FolderRefusal): Promise<void> {
  const { text, items } = refusalText(refusal);
  await message(product("folderRefused"), items.length ? itemList(text, items) : text, "warning");
}

/** The folder the user chooses for `change`; null when the chooser is cancelled. */
async function chosen(change: FolderChange): Promise<FolderChoice | null> {
  if (change === "Default") return { type: "Default" };
  const picked = await run({ type: "Folder", op: { type: "Pick", title: product(change === "New" ? "folderPickNew" : "folderPickExisting") } });
  return picked?.type === "FolderChosen" ? { type: change, path: picked.path } : null;
}

/** Shows what `plan` does, its full path first; true when the user wants it. */
function confirmPlan(change: FolderChange, plan: FolderPlanView, unavailable: boolean): Promise<boolean> {
  const title = plan.existing ? change === "Existing" ? "folderConfirmExisting" : "folderConfirmFound" : change === "Default" ? "folderConfirmDefault" : "folderConfirmNew";
  const body = node("div", "", "setup-plan setup-folder-plan");
  const note = (text: string, className = "") => body.append(node("p", text, className));
  note(product(plan.existing ? "folderConfirmExistingText" : "folderConfirmNewText"));
  row(body, product("folderPath"), plan.path);
  row(body, product("folderFree"), size(plan.free));
  if (plan.attachment) note(product(plan.attachment === "Network" ? "folderConfirmNetwork" : "folderConfirmRemovable"), "setup-warning");
  if (unavailable) note(product("folderConfirmUnavailable"), "setup-warning");
  else if (plan.games) note(product("folderConfirmGames", String(plan.games)));
  if (plan.missing_engines.length) body.append(itemList(product("folderMissingEngines"), plan.missing_engines));
  if (plan.missing_settings.length) body.append(itemList(product("folderMissingSettings"), plan.missing_settings.map(settingName)));
  return ask(product(title), body, product(plan.existing ? "folderUse" : "folderCreate"), product("cancel"));
}

let asking = false;
/** Chooses, checks and confirms another location, then begins the change; its progress and end
 *  arrive in the view. True when it began. */
export async function changeFolder(change: FolderChange): Promise<boolean> {
  if (asking) return false;
  asking = true;
  try {
    const choice = await chosen(change);
    if (!choice) return false;
    setupStatus(product("folderPlanning"));
    const planned = await run({ type: "Folder", op: { type: "Plan", choice } });
    setupStatus("");
    if (planned?.type !== "Folder") return false;
    if (planned.result.type === "Refused") { await showRefusal(planned.result.refusal); return false; }
    if (planned.result.type !== "Plan") return false;
    const { plan } = planned.result;
    if (!(await confirmPlan(change, plan, !!state.view?.folder.problem))) return false;
    const begun = await run({ type: "Folder", op: { type: "Switch", plan: plan.id } });
    if (begun?.type !== "Folder") return false;
    if (begun.result.type === "Refused") { await showRefusal(begun.result.refusal); return false; }
    return true;
  } finally { asking = false; }
}

/** 重试: true when the folder can be used again. */
export async function retryFolder(): Promise<boolean> {
  return (await run({ type: "Folder", op: { type: "Retry" } }))?.type === "Done";
}

/** The path of the folder, or of the record when nobody knows the folder, with its row's name. */
export function folderPlace(folder: FolderView): [label: string, path: string] {
  return folder.path === null ? [product("folderRecord"), folder.record ?? ""] : [product("folderPath"), folder.path];
}

/** Gives the focus back to the page after a question or message closed: its controls may have been
 *  drawn again meanwhile, and keys would go to the workbench. */
let regainFocus: (() => void) | null = null;

// How each change ended, once: the status line, and a message for what the user has to know.
let ended = 0;
registerViewHandler(({ folder }) => {
  const outcome = folder.outcome;
  if (!outcome || outcome.id <= ended) return;
  ended = outcome.id;
  setupStatus(endText(outcome.end), true);
  void (async () => {
    if (outcome.end.type === "Refused") await showRefusal(outcome.end.refusal);
    if (outcome.remaining.length) await message(t("AutoSetup.navLocation"), itemList(product("folderRemaining"), outcome.remaining), "warning");
    regainFocus?.();
  })();
});

export function locationCard(): SetupCard {
  const element = node("div", "", "setup-location");
  let last = "", progress: HTMLElement | null = null, cancel: HTMLButtonElement | null = null;
  const measure = () => void run({ type: "Folder", op: { type: "Measure" } });
  /** The control last used here. */
  let used = "";
  const focus = () => {
    if (document.activeElement !== document.body || !element.isConnected) return;
    (element.querySelector<HTMLElement>(`[data-key="${CSS.escape(used)}"]:not(:disabled)`) ?? (cancel?.disabled === false ? cancel : element.closest<HTMLElement>("[role='dialog']")))?.focus();
  };
  const change = (key: string, text: string, kind: FolderChange) => action(key, text, async () => {
    used = key; regainFocus = focus;
    await changeFolder(kind);
    focus();
  });

  function draw(folder: FolderView): void {
    const { problem, task } = folder, portable = folder.place === "Portable", busy = !!task || setupBusy();
    progress = cancel = null;
    element.replaceChildren();
    const place = section(product("folderTitle"), product("folderHint"));
    if (problem) {
      const warning = node("p", problemText(problem), "setup-warning"); warning.dataset.key = "setup.location.problem"; warning.setAttribute("role", "status");
      place.append(warning);
    }
    row(place, ...folderPlace(folder)).dataset.key = "setup.location.path";
    if (problem) place.append(node("p", product("problemEffect"), "setup-hint"));
    else {
      const measured = (bytes: number | null) => bytes === null && folder.empty === null ? product("folderMeasuring") : size(bytes);
      row(place, product("folderUsed"), measured(folder.used)).dataset.key = "setup.location.used";
      row(place, product("folderFree"), measured(folder.free)).dataset.key = "setup.location.free";
    }
    if (portable) place.append(node("p", product("folderPortable"), "setup-hint"));
    if (problem) {
      const retry = action("setup.location.retry", product("folderRetry"), async () => { if (!(await retryFolder())) setupStatus(product("problemStill")); });
      retry.classList.add("primary");
      actions(place, retry, ...(folder.no_locks ? [] : [change("setup.location.other", product("folderChooseOther"), "New"), change("setup.location.default", product("folderUseDefault"), "Default")]));
    } else {
      actions(place,
        action("setup.location.open", product("setupOpenFolder"), () => resourceCommand({ type: "OpenResourceFolder" })),
        action("setup.location.openGames", product("folderOpenGames"), () => run({ type: "OpenGamesFolder" })));
    }
    if (folder.no_locks && !portable) place.append(node("p", product("folderCannot", product("folderNoLocks", folder.no_locks)), "setup-hint"));
    element.append(place);

    if (task) {
      const going = section(product("folderTaskName"));
      progress = node("p", phaseText(task)); progress.dataset.key = "setup.location.progress"; progress.setAttribute("role", "status");
      cancel = action("setup.location.cancel", product("cancel"), () => run({ type: "Folder", op: { type: "Cancel" } }), task.phase !== "Cancelling");
      going.append(progress); actions(going, cancel);
      element.append(going);
    } else if (!problem && !portable && !folder.no_locks && folder.empty !== null) {
      // A folder with content goes nowhere yet: another existing one can take its place.
      const other = section(product("folderChangeTitle"), product(folder.empty ? "folderChangeEmpty" : "folderChangeExisting"));
      const controls = [change("setup.location.existing", product("folderUseExisting"), "Existing")];
      if (folder.empty) {
        controls.unshift(change("setup.location.change", product("folderChange"), "New"));
        if (folder.place === "Chosen") controls.push(change("setup.location.default", product("folderUseDefault"), "Default"));
      }
      actions(other, ...controls);
      element.append(other);
    }
    if (folder.left.length) {
      const before = section(product("folderLeftTitle"), product("folderLeftHint"));
      for (const left of folder.left) {
        const line = node("div", "", "setup-folder-left"), name = node("span", left.path, "setup-info-value");
        line.append(name, node("span", left.missing ? product("folderLeftMissing") : size(left.size), "setup-hint"));
        const open = action("setup.location.openLeft", product("folderOpen"), () => run({ type: "Folder", op: { type: "OpenLeft", path: left.path } }), !left.missing);
        open.setAttribute("aria-label", `${product("folderOpen")} ${left.path}`);
        line.append(open);
        before.append(line);
      }
      element.append(before);
    }
    if (busy) for (const el of element.querySelectorAll<HTMLButtonElement>("[data-key^='setup.location.']")) {
      if (el instanceof HTMLButtonElement && el !== cancel && !el.dataset.key!.startsWith("setup.location.open")) el.disabled = true;
    }
  }

  return {
    element,
    reveal: measure,
    dispose: () => { regainFocus = null; },
    update({ folder }: WorkbenchView) {
      // Drawn again when what it shows changes, not on each copied file: a press on 取消 would be lost.
      const shape = JSON.stringify([{ ...folder, outcome: null, task: folder.task && folder.task.phase }, setupBusy()]);
      if (shape !== last) {
        last = shape;
        const inside = element.contains(document.activeElement);
        if (inside) used = (document.activeElement as HTMLElement).dataset.key ?? "";
        draw(folder);
        if (inside) focus();
      } else if (progress && folder.task) progress.textContent = phaseText(folder.task);
    },
  };
}
