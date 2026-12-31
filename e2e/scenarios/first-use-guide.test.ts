// A first start with a blank HOME opens 初始化设置 (the first-use guide). Choosing English in its
// language list asks to restart; 立即重启 restarts the application in English, back at the guide's
// first step. Going through the guide with its main button (setting the engine up later) and 完成
// ends it: the settings file holds English and the finished guide, the main window shows English,
// and the next start with the same HOME does not open the guide again.

import { readFileSync } from "node:fs";
import { join } from "node:path";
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
      await s.input.click("guide.engine.later");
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
