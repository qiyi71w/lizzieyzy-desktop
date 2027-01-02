// The first-use guide as the scenarios go through it: a control of its page, the engines and games
// folder changed on the engine page, and a KataGo set up there.

import { chmodSync, copyFileSync, mkdirSync, readFileSync, writeFileSync } from "node:fs";
import { join } from "node:path";
import type { EngineAssets } from "./assets.ts";
import { Blocked } from "./results.ts";
import type { Session } from "./session.ts";

/** The guide has nine steps; a few more presses mean it is stuck. */
export const MAX_STEPS = 12;
/** The file that marks an engines and games folder. */
export const MARKER = ".lizzieyzy-next-data";

/** Clicks the control `key` of the guide's page, scrolled into view first. */
export async function clickInPage(s: Session, key: string): Promise<void> {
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
export function katago(s: Session, program: string, weight: string, config: string): void {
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

/** Goes to the engine page of a first start and, with the button `key`, has the engines and games
 *  folder changed to `folder` by choosing `place`. */
export async function changeFolder(s: Session, key: string, place: string, folder: string): Promise<void> {
  await s.waitFor("the guide open at its first step", (o) => o.ui.onboarding?.step === "Welcome");
  await s.input.click("guide.primary");
  await s.waitFor("the engine page offers the change", (o) => o.ui.onboarding?.step === "Engine" && o.ui.targets.some((t) => t.key === key && !t.off));
  await clickInPage(s, key);
  await s.input.chooseFile(place);
  await s.waitFor("the question names the folder", (o) => o.ui.dialogs.some((d) => d.body.includes(folder)));
  await s.input.key("Return");
  await s.waitFor("the page shows the folder now in use and its free space", (o) => {
    const shown = (key: string) => o.ui.targets.find((t) => t.key === key)?.text ?? "";
    return o.view.folder.path === folder && o.view.folder.place === "Chosen" && !o.view.folder.task && !o.ui.dialogs.length
      && shown("guide.location.path") === folder && /\d/.test(shown("guide.location.free"));
  });
}

/** Confirms the chosen engine's setup, finishes the guide and waits for the engine. */
export async function finishWithEngine(s: Session, inCommand: string): Promise<void> {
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
