// On the engine page of a first start, 更换位置 makes a new engines and games folder in another
// place, and a KataGo already on the computer is set up. The guide ends and the engine starts.

import { existsSync, mkdirSync } from "node:fs";
import { join } from "node:path";
import { changeFolder, clickInPage, finishWithEngine, katago, MARKER } from "../harness/guide.ts";
import { scenario } from "../harness/scenario.ts";

scenario("first use guide puts the folder in another location and sets up an engine", { blankHome: true }, async (s) => {
  const place = join(s.dir, "disk"), folder = join(place, "lizzieyzy-next-data"), tools = join(s.dir, "tools");
  mkdirSync(place);
  // The weight and the configuration beside the program are found without further questions.
  katago(s, join(tools, "katago"), join(tools, "net.bin.gz"), join(tools, "gtp.cfg"));
  await changeFolder(s, "guide.location.change", place, folder);
  if (!existsSync(join(folder, MARKER))) throw new Error("the new folder is not marked");

  await clickInPage(s, "guide.engine.chooseProgram");
  await s.input.chooseFile(join(tools, "katago"));
  await s.waitFor("the chosen engine checked", (o) => o.ui.onboarding?.primary.disabled === false && o.ui.targets.find((t) => t.key === "guide.engine.local")?.checked, 30_000);
  await finishWithEngine(s, join(tools, "katago"));
});
