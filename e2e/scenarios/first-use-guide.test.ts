// A first start with a blank HOME opens 初始化设置 (the first-use guide). Choosing English in its
// language list asks to restart; 立即重启 restarts the application in English, back at the guide's
// first step. Going through the guide with its main button (setting the engine up later) and 完成
// ends it: the settings file holds English and the finished guide, the main window shows English,
// and the next start with the same HOME does not open the guide again.
//
// Two more first starts put the engines and games folder elsewhere on the engine page. One makes a
// new folder in another place and sets up a KataGo already on the computer; the other uses an
// existing folder and the engine package and weight in it, without a download. Both finish the
// guide, and the engine then starts.

import { chmodSync, copyFileSync, existsSync, mkdirSync, readFileSync, statSync, writeFileSync } from "node:fs";
import { join } from "node:path";
import { type EngineAssets, engineAsset } from "../harness/assets.ts";
import { Blocked } from "../harness/results.ts";
import { scenario } from "../harness/scenario.ts";
import type { Observation, Session } from "../harness/session.ts";

/** The language list's order (ui/src/workbench/displayPage.ts LANGUAGES): System, 简体中文,
 *  繁體中文, English. */
const ENGLISH_DOWN = 3;
/** The guide has nine steps; a few more presses mean it is stuck. */
const MAX_STEPS = 12;

interface SavedSettings {
  ui?: { language?: string };
  onboarding?: unknown;
}

function readSettings(s: Session): { text: string; saved: SavedSettings | null } {
  try {
    const text = readFileSync(join(s.home, ".config", "cn.lizzieyzy.desktop", "config.json"), "utf8");
    return { text, saved: JSON.parse(text) as SavedSettings };
  } catch {
    return { text: "", saved: null };
  }
}

/** Clicks the control `key` of the guide's page, scrolled into view first. */
async function clickInPage(s: Session, key: string): Promise<void> {
  await s.until(`${key} in view`, async () => {
    const { targets, onboarding } = await s.ui();
    const target = targets.find((t) => t.key === key && !t.off);
    if (!target || !onboarding) return false;
    const { box, footerTop } = onboarding, top = box.y + 50;
    if (target.y - target.h / 2 >= top && target.y + target.h / 2 <= footerTop) return true;
    await s.input.wheel({ x: box.x + box.width / 2, y: (top + footerTop) / 2 }, target.y > (top + footerTop) / 2 ? "down" : "up", 1);
    return false;
  });
  await s.input.click(key);
}

/** A program that runs the official KataGo with a weight, and a configuration that logs into the
 *  scenario's folder. */
function katago(s: Session, program: string, weight: string, config: string): void {
  if (!process.env.E2E_ASSETS) throw new Blocked(`engine assets unavailable: ${process.env.E2E_ASSETS_BLOCKED ?? "not prepared"}`);
  const assets = JSON.parse(process.env.E2E_ASSETS) as EngineAssets;
  for (const file of [program, weight, config]) mkdirSync(join(file, ".."), { recursive: true });
  writeFileSync(program, `#!/bin/sh\nexec "${assets.katago}" "$@"\n`);
  chmodSync(program, 0o755);
  copyFileSync(assets.network, weight);
  const logs = join(s.dir, "gtp-logs");
  mkdirSync(logs, { recursive: true });
  writeFileSync(config, readFileSync(assets.gtpExample, "utf8")
    .replace(/^logDir = .*$/m, `logDir = ${logs}`)
    .replace(/^numSearchThreads = .*$/m, "numSearchThreads = 2"));
}

const MARKER = ".lizzieyzy-next-data";

/** Goes to the engine page of a first start and, with the button `key`, has the engines and games
 *  folder changed to `folder` by choosing `place`. */
async function changeFolder(s: Session, key: string, place: string, folder: string): Promise<Observation> {
  await s.waitFor("the guide open at its first step", (o) => o.ui.onboarding?.step === "Welcome");
  await s.input.click("guide.primary");
  await s.waitFor("the engine page offers the change", (o) => o.ui.onboarding?.step === "Engine" && o.ui.targets.some((t) => t.key === key && !t.off));
  await clickInPage(s, key);
  await s.input.chooseFile(place);
  await s.waitFor("the question names the folder", (o) => o.ui.dialogs.some((d) => d.body.includes(folder)));
  await s.input.key("Return");
  return s.waitFor("the page shows the folder now in use and its free space", (o) =>
    o.view.folder.path === folder && !o.view.folder.task && o.view.folder.free !== null && !o.ui.dialogs.length
      && o.ui.targets.find((t) => t.key === "guide.location.path")?.text === folder && o);
}

/** Confirms the chosen engine's setup, finishes the guide and waits for the engine. */
async function finishWithEngine(s: Session, inCommand: string): Promise<void> {
  await s.input.click("guide.primary");
  await s.waitFor("the weight asked for", (o) => o.ui.targets.some((t) => t.key === "setup.plan.weight"));
  await s.input.key("Return");
  await s.waitFor("the command to confirm", (o) => o.ui.targets.some((t) => t.key === "setup.plan.command" && t.text.includes(inCommand)), 30_000);
  await s.input.key("Return");
  await s.waitFor("the guide goes on once the engine is added", (o) => o.ui.onboarding?.step === "Rules" && o.view.settings.engine.engines.length === 1);
  for (let step = 0; ; step++) {
    const guide = (await s.observe()).ui.onboarding;
    if (!guide) break;
    if (step >= MAX_STEPS) throw new Error(`the guide did not end after ${MAX_STEPS} presses (at ${guide.step})`);
    await s.input.click("guide.primary");
    await s.waitFor(`the guide went on from ${guide.step}`, (p) => p.ui.onboarding?.step !== guide.step);
  }
  await s.waitFor("the engine starts after the guide", (o) => o.view.settings.onboarding.state === "Completed" && o.view.engine.foreground?.ready, 30_000);
}

const menuShowsEnglish = (o: Observation) =>
  o.view.settings.active_language === "EnUs" && o.ui.targets.find((t) => t.key === "Menu.fileMenu")?.text === "File";

scenario("first use guide sets the language and does not open again", { blankHome: true }, async (s) => {
  await s.waitFor("the first-use guide open at its first step", (o) =>
    o.ui.onboarding?.step === "Welcome" && o.view.settings.onboarding.state === "InProgress" && o.view.settings.active_language !== "EnUs");

  // With no Java folder, Fresh is the default. The most recent choice (not the
  // previous full import) must survive a language restart on this same page.
  const source = (o: Observation, key: string) => o.ui.targets.some(t => t.key === `guide.source.${key}` && t.checked);
  await s.waitFor("fresh start by default without a Java folder", o => source(o, "fresh"));
  await s.input.click("guide.source.import");
  await s.waitFor("full import selected", o => source(o, "import"));
  await s.input.click("guide.source.engines");
  await s.waitFor("only engines selected", o => source(o, "engines"));

  // The language list, opened by a click, then English chosen with the keyboard.
  await s.input.openSelect("guide.language");
  for (let i = 0; i < ENGLISH_DOWN; i++) await s.input.key("Down");
  await s.input.key("Return");
  await s.waitFor("the restart question for English", (o) => o.ui.targets.some((t) => t.key === "guide.language.restart"));
  await s.input.click("guide.language.restart");
  await s.followRestart("restart in English");
  await s.waitFor("restarted in English, the guide back at its first step", (o) => o.ui.onboarding?.step === "Welcome" && menuShowsEnglish(o));
  await s.waitFor("only engines still selected after restart", o => source(o, "engines"));
  await s.input.click("guide.primary");
  await s.waitFor("the Java folder can be chosen manually", o => o.ui.onboarding?.step === "Import" &&
    o.ui.onboarding.primary.disabled && o.ui.targets.some(t => t.key === "import-browse"));
  await s.input.click("guide.back");
  await s.waitFor("back to the chosen source", o => source(o, "engines"));
  await s.input.click("guide.source.fresh");
  await s.waitFor("fresh start removes the import step", o => source(o, "fresh") && !o.ui.targets.some(t => t.key === "guide.step.Import"));
  await s.input.click("guide.primary");
  await s.waitFor("fresh start goes directly to engine setup", o => o.ui.onboarding?.step === "Engine");

  for (let step = 0; ; step++) {
    const o = await s.observe();
    const guide = o.ui.onboarding;
    if (!guide) break;
    if (step >= MAX_STEPS) throw new Error(`the guide did not end after ${MAX_STEPS} presses (at ${guide.step})`);
    if (guide.step === "Engine") {
      // No engine to set up here: 稍后设置.
      await clickInPage(s, "guide.engine.later");
      await s.waitFor("the engine set up later", (p) => p.ui.targets.find((t) => t.key === "guide.engine.later")?.checked && !p.ui.onboarding?.primary.disabled);
    }
    await s.input.click("guide.primary");
    await s.waitFor(`the guide went on from ${guide.step}`, (p) => p.ui.onboarding?.step !== guide.step);
  }
  const finished = await s.waitFor("the guide finished: closed and recorded as completed, the window in English", (o) =>
    o.ui.onboarding === null && o.view.settings.onboarding.state === "Completed" && o.view.settings.language === "EnUs" && menuShowsEnglish(o) && o);
  if (finished.ui.dialogs.length) throw new Error(`a dialog is open after the guide: ${finished.ui.dialogs.map((d) => d.title).join(", ")}`);
  await s.until("the settings file holds English and the finished guide", async () => {
    const { saved } = readSettings(s);
    return saved?.ui?.language === "EnUs" && JSON.stringify(saved.onboarding ?? null).includes("Completed");
  }).catch((e: unknown) => {
    throw new Error(`${e instanceof Error ? e.message : String(e)}: ${readSettings(s).text.slice(0, 400)}`);
  });

  await s.input.click("window.close");
  await s.appEnded("closing the main window");
  await s.relaunch();
  // The guide would open right after start-up; it stays closed while the page shows English.
  const steadyFrom = Date.now();
  await s.waitFor("the next start shows English without the guide", (o) => {
    if (o.ui.onboarding !== null || o.view.settings.onboarding.state !== "Completed") throw new Error("the first-use guide opened again");
    return menuShowsEnglish(o) && Date.now() - steadyFrom >= 2000;
  });
});

scenario("first use guide puts the folder in another location and sets up an engine", { blankHome: true }, async (s) => {
  const place = join(s.dir, "disk"), folder = join(place, "lizzieyzy-next-data"), tools = join(s.dir, "tools");
  mkdirSync(place);
  // The weight and the configuration beside the program are found without further questions.
  katago(s, join(tools, "katago"), join(tools, "net.bin.gz"), join(tools, "gtp.cfg"));
  const changed = await changeFolder(s, "guide.location.change", place, folder);
  if (changed.view.folder.place !== "Chosen" || !existsSync(join(folder, MARKER))) throw new Error("the new folder is not in use");

  await clickInPage(s, "guide.engine.chooseProgram");
  await s.input.chooseFile(join(tools, "katago"));
  await s.waitFor("the chosen engine checked", (o) => o.ui.onboarding?.primary.disabled === false && o.ui.targets.find((t) => t.key === "guide.engine.local")?.checked, 30_000);
  await finishWithEngine(s, join(tools, "katago"));
});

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
