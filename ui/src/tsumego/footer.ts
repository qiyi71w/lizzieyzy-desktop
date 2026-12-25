// The bottom row, always in sight: 返回原谱, or 返回局部研究 while a study waits in the session, then
// 换一题 and 保存 as menus opening over the panel, or 完成 in 改题.
import { run, saveRecordAs, saveStamp } from "../app";
import { confirm } from "../dialogs";
import { icon } from "../design/icons";
import { product, t } from "../i18n";
import { finishTsumegoEditing, previousProblem, showPrevious, SOURCES } from "./edit";
import { box, button, capsule, greyed, type Part, segment, send, shell, ui } from "./parts";
import { toStudy } from "./study";

/** 返回原谱, by the bottom row or, whatever that row goes back to, by closing the panel. */
export async function backToRecord(): Promise<void> {
  await send({ op: "Exit" });
}

async function exportProblem(): Promise<void> {
  const r = await send({ op: "ExportProblemSgf", suggested_name: `${product("tsumegoProblemFile")}_${saveStamp()}` });
  if (r?.type === "NeedsTsumegoProblemOverwriteConfirmation" && (await confirm(t("LizzieFrame.warning"), t("LizzieFrame.prompt.sgfExists")))) {
    await send({ op: "ExportProblemSgfTo", path: r.path });
  }
}

interface MenuItem {
  key: string;
  label: string;
  title?: string;
  act: () => void;
}

/** A menu of the bottom row, opening upwards inside the panel. Opening it takes the keyboard to its
 *  first item, choosing gives it back to the button. */
function menu(name: string, label: string, items: MenuItem[]) {
  const key = `tsumego.menu.${name}`;
  const opener = segment(key, label, () => {
    const open = ui.menu !== name;
    ui.menu = open ? name : null;
    shell.repaint();
    shell.focus(open ? items[0].key : key);
  });
  opener.append(icon("chevron-up"));
  opener.setAttribute("aria-haspopup", "menu");
  const popup = box("ts-popup");
  popup.setAttribute("role", "menu");
  popup.setAttribute("aria-label", label);
  const rows = items.map((item) => {
    const row = button(item.key, "ts-item", () => {
      if (row.getAttribute("aria-disabled") === "true") return;
      ui.menu = null;
      shell.repaint();
      shell.focus(key);
      item.act();
    });
    row.textContent = item.label;
    if (item.title) row.title = item.title;
    row.setAttribute("role", "menuitem");
    popup.append(row);
    return row;
  });
  const el = document.createElement("span");
  el.className = "ts-menu";
  el.append(capsule(`${key}.cap`, "", opener), popup);
  return {
    el,
    rows,
    show(): void {
      const open = ui.menu === name;
      popup.hidden = !open;
      opener.setAttribute("aria-expanded", String(open));
    },
  };
}

export function footer(): Part {
  const back = segment("tsumego.back", product("tsumegoBack"), () => void backToRecord());
  const study = segment("tsumego.toStudy", product("tsumegoToStudy"), () => void toStudy());
  const finish = segment("tsumego.finish", product("tsumegoFinish"), () => void finishTsumegoEditing(), product("tsumegoFinishTip"));
  finish.classList.add("ts-primary");
  const finishing = capsule("tsumego.finishCap", "", finish);
  const problem = menu("problem", product("tsumegoAnother"), [
    ...SOURCES.map(([key, name, act]) => ({ key: `tsumego.menu.problem.${key}`, label: product(name), act })),
    { key: "tsumego.menu.problem.previous", label: t("Menu.previousTsumego"), act: () => void previousProblem() },
  ]);
  const previous = problem.rows[SOURCES.length];
  const save = menu("save", product("tsumegoSave"), [
    { key: "tsumego.keep", label: product("tsumegoKeep"), act: () => void run({ type: "Tsumego", op: { op: "KeepOnMainBoard" } }) },
    { key: "tsumego.saveAs", label: product("tsumegoSaveAs"), act: () => void saveRecordAs() },
    { key: "tsumego.exportProblem", label: product("tsumegoExportProblem"), title: product("tsumegoExportProblemTip"), act: () => void exportProblem() },
  ]);
  const el = box("ts-foot", capsule("tsumego.leave", "", back, study), box("ts-foot-end", problem.el, save.el, finishing));
  return {
    el,
    show(s) {
      const editing = s.phase === "Editing";
      back.hidden = s.study_kept;
      study.hidden = !s.study_kept;
      finishing.hidden = !editing;
      greyed(finish, !s.problem_stone_count);
      problem.el.hidden = editing || !!s.study;
      save.el.hidden = editing;
      // 局部研究 has no problem of its own to export.
      save.rows[2].hidden = !!s.study;
      showPrevious(previous);
      problem.show();
      save.show();
    },
  };
}
