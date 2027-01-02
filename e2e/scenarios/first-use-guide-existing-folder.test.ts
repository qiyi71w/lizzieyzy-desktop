// On the engine page of a first start, 选用已有文件夹 takes an existing engines and games folder, and
// the engine package and weight in it are set up without a download. The guide ends and the engine
// starts.

import { existsSync, statSync, writeFileSync } from "node:fs";
import { join } from "node:path";
import { engineAsset } from "../harness/assets.ts";
import { changeFolder, clickInPage, finishWithEngine, katago, MARKER } from "../harness/guide.ts";
import { scenario } from "../harness/scenario.ts";

scenario("first use guide uses an existing folder with its engine and weight", { blankHome: true }, async (s) => {
  const folder = join(s.dir, "disk", "lizzieyzy-next-data"), program = join(folder, "engines", "linux-cpu", "katago");
  katago(s, program, join(folder, "weights", "net.bin.gz"), join(folder, "configs", "gtp.cfg"));
  writeFileSync(join(folder, MARKER), "");
  const asset = engineAsset();
  writeFileSync(join(folder, "engines", "linux-cpu", "resource.json"), JSON.stringify({
    assetId: "linux-cpu", version: asset.releaseTag, archiveSha256: asset.sha256, executableSha256: asset.executableSha256,
    executable: "katago", executableSize: statSync(program).size, source: "download", installedAt: 0, experimentalBackend: null,
  }));
  await changeFolder(s, "guide.location.existing", folder, folder);
  await s.waitFor("the page only shows the folder with content and offers its engine", (o) =>
    o.ui.targets.some((t) => t.key === "guide.location.page") && !o.ui.targets.some((t) => t.key === "guide.location.change")
      && o.ui.targets.some((t) => t.key === "guide.engine.installed"), 30_000);
  await clickInPage(s, "guide.engine.installed");
  await s.waitFor("the folder's engine chosen", (o) => o.ui.onboarding?.primary.disabled === false && o.ui.targets.find((t) => t.key === "guide.engine.installed")?.checked);
  await finishWithEngine(s, program);
  if (existsSync(join(folder, "downloads"))) throw new Error("something was downloaded");
});
