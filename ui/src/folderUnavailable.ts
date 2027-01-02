// The 引擎与棋谱文件夹 cannot be used at the program's start (its disk is not connected, say): why, and
// 重试, 选择其他位置 and 改用默认位置, before the first-use guide (startNotices.ts). Closed without an
// answer, 引擎设置's 存放位置 page keeps offering the same.
import { registerViewHandler, state } from "./app";
import { options } from "./dialogs";
import { product } from "./i18n";
import { openEngineSettings } from "./setup/dialog";
import { changeFolder, folderPlace, retryFolder } from "./setup/location";
import { problemText } from "./setup/locationText";
import { startNotice } from "./startNotices";

async function notice(): Promise<void> {
  let still = false;
  for (;;) {
    const folder = state.view?.folder;
    if (!folder?.problem) return;
    const [label, path] = folderPlace(folder);
    const text = [still ? product("problemStill") : "", problemText(folder.problem), `${label}: ${path}`, "", product("problemEffect")];
    if (folder.no_locks) text.push("", product("folderCannot", product("folderNoLocks", folder.no_locks)));
    const choices: [label: string, key: string, act: () => Promise<boolean>][] = [
      [product("folderRetry"), "folder.retry", async () => (still = !(await retryFolder()), !still)],
    ];
    if (!folder.no_locks) {
      // The change shows its progress, and how it ended, on 存放位置.
      const change = (kind: "New" | "Default") => async () => {
        const begun = await changeFolder(kind);
        if (begun) await openEngineSettings("location");
        return begun;
      };
      choices.push([product("folderChooseOther"), "folder.other", change("New")], [product("folderUseDefault"), "folder.default", change("Default")]);
    }
    choices.push([product("close"), "folder.close", async () => true]);
    const answer = await options(product("problemTitle"), (still ? text : text.slice(1)).join("\n"), choices.map(([name, key]) => [name, key]), 0);
    if (answer < 0 || await choices[answer][2]()) return;
  }
}

let first = true;
registerViewHandler((view) => {
  if (!first) return;
  first = false;
  if (view.folder.problem) startNotice(notice());
});
