// The engines and games folder moves to another place from 引擎设置's 存放位置 page: the question names
// the new path, KataGo, which runs from the folder, comes back from the new place and analyses
// again, nothing stays at the old place, and the File menu opens the games in the new one.

import { existsSync, mkdirSync, readdirSync, writeFileSync } from "node:fs";
import { join } from "node:path";
import { engineReady } from "../harness/engine.ts";
import { scenario } from "../harness/scenario.ts";
import { ENGINE_ID } from "../harness/session.ts";

/** The name of the folder made in the chosen place. */
const FOLDER_NAME = "lizzieyzy-next-data";

scenario("the engines and games folder moves and its engine analyses again", { engine: true, engineInFolder: true, recordOpened: true }, async (s) => {
  await engineReady(s, ENGINE_ID);
  writeFileSync(join(s.folder, "my notes.txt"), "kept");
  const content = readdirSync(s.folder).sort();
  const disk = join(s.dir, "disk");
  mkdirSync(disk);
  const moved = join(disk, FOLDER_NAME);

  await s.input.click("engine.setup");
  await s.input.click("setup.nav.location");
  await s.waitFor("the page tells where the folder is and offers to move it", (o) => {
    const control = o.ui.targets.find((t) => t.key === "setup.location.change");
    return o.view.folder.path === s.folder && control && !control.off;
  });
  await s.input.click("setup.location.change");
  await s.input.chooseFile(disk);
  await s.waitFor("the question names the new path", (o) => o.ui.dialogs.some((d) => JSON.stringify(d).includes(moved)));
  await s.input.key("Return");

  await s.waitFor("the folder in use is the one in the new place", (o) => o.view.folder.path === moved && o.view.folder.place === "Chosen" && !o.view.folder.task, 30_000);
  await s.waitFor("the same engine entry analyses from the new place", (o) => {
    const engine = o.view.engine;
    const entry = o.view.settings.engine.engines[engine.foreground?.index ?? -1];
    return engine.foreground?.ready && entry?.id === ENGINE_ID && entry.command.includes(moved) && engine.analysing && (o.view.analysis?.visits ?? 0) > 0 && o.ui.candidateCount > 0;
  }, 60_000);
  const now = readdirSync(moved).sort();
  if (existsSync(s.folder) || content.some((name) => !now.includes(name))) {
    throw new Error(`the folder did not move whole: ${now.join(", ")}; the old one ${existsSync(s.folder) ? "is still there" : "is gone"}`);
  }

  await s.input.click("setup.close");
  await s.input.click("Menu.fileMenu");
  await s.input.click("Menu.openAutoSavedGames");
  await s.until("the games folder in the new place opened", async () => s.opened().at(-1) === join(moved, "games"));
});
