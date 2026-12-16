// 设置 > 综合设置: a setting changed and saved with 确定 is written to the settings file and takes
// effect on the workbench at once (显示小棋盘 off hides the sub board); another one changed and then
// dropped with 取消 leaves both the settings file and the workbench as they were (显示状态面板
// stays on).

import { readFileSync } from "node:fs";
import { join } from "node:path";
import { scenario } from "../harness/scenario.ts";
import type { Session } from "../harness/session.ts";

/** The settings rows' switches: their data-key is the row's setting target. */
const SUB_BOARD = "config.display.sub-board";
const STATUS = "config.display.status";

interface SavedSettings {
  layouts?: { current?: { BuiltIn?: string }; built_in?: { format: string; panels: { sub_board?: boolean } }[] };
}

function settingsFile(s: Session): string {
  return join(s.home, ".config", "cn.lizzieyzy.desktop", "config.json");
}

function readSettings(s: Session): string {
  try {
    return readFileSync(settingsFile(s), "utf8");
  } catch {
    return "";
  }
}

/** The saved 显示小棋盘 of the built-in layout in use; undefined when not written. */
function savedSubBoard(text: string, format: string): boolean | undefined {
  if (!text) return undefined;
  const saved = JSON.parse(text) as SavedSettings;
  return saved.layouts?.built_in?.find((l) => l.format === format)?.panels.sub_board;
}

async function openSettings(s: Session): Promise<void> {
  await s.input.click("Menu.settings");
  await s.input.click("Menu.comprehensiveSettings");
  await s.waitFor("综合设置 open with its display rows", (o) => o.ui.targets.some((t) => t.key === SUB_BOARD) && o.ui.dialogs.length === 1);
}

scenario("general settings save a change and cancel another", {}, async (s) => {
  const start = await s.waitFor("the workbench shows the sub board and the status panel", (o) =>
    o.ui.layout?.shown.sub && o.ui.layout.shown.status && o);
  const current = start.view.settings.layouts.current;
  if (!("BuiltIn" in current)) throw new Error(`the start layout is not a built-in one: ${JSON.stringify(current)}`);
  const format = current.BuiltIn;

  await openSettings(s);
  await s.input.click(SUB_BOARD);
  await s.waitFor("显示小棋盘 switched off in the draft", (o) => o.ui.targets.find((t) => t.key === SUB_BOARD)?.checked === false);
  await s.input.click("settings.apply");
  await s.waitFor("确定 closed the dialog and the sub board is hidden at once", (o) => o.ui.dialogs.length === 0 && o.ui.layout?.shown.sub === false && o.ui.layout.shown.status);
  const saved = await s.until("the settings file holds 显示小棋盘 off", async () => savedSubBoard(readSettings(s), format) === false && readSettings(s));

  await openSettings(s);
  await s.input.click(STATUS);
  await s.waitFor("显示状态面板 switched off in the draft", (o) => o.ui.targets.find((t) => t.key === STATUS)?.checked === false);
  await s.input.click("settings.cancel");
  await s.waitFor("取消 closed the dialog, the workbench unchanged", (o) => o.ui.dialogs.length === 0 && o.ui.layout?.shown.status === true && o.ui.layout.shown.sub === false);
  // Nothing more is written: the file stays as saved for a while after the dialog closed.
  const until = Date.now() + 1500;
  await s.until("the settings file unchanged after 取消", async () => {
    if (readSettings(s) !== saved) throw new Error("取消 changed the settings file");
    return Date.now() >= until;
  });
  await openSettings(s);
  await s.waitFor("综合设置 shows 显示状态面板 still on and 显示小棋盘 off", (o) =>
    o.ui.targets.find((t) => t.key === STATUS)?.checked === true && o.ui.targets.find((t) => t.key === SUB_BOARD)?.checked === false);
  await s.input.click("settings.cancel");
  await s.waitFor("the dialog closed", (o) => o.ui.dialogs.length === 0);
});
