// Operating controls that take more than a click, through `Input` only: a select box's option,
// a dialog's labelled choice or keyless button, a control of another application window.

import { type Session, ScenarioFailure } from "./session.ts";

/** How many options a select box is stepped through at most. */
const MAX_OPTIONS = 40;

/** Chooses the option of the select box under `key` that `wanted` accepts (by the text it shows),
 *  with the keyboard: a click opens the box's list and Escape closes it again, leaving the box
 *  focused; Home goes to its first option, then Down steps on until the box shows that option. */
export async function chooseOption(s: Session, key: string, what: string, wanted: (text: string) => boolean): Promise<void> {
  const shown = async () => (await s.ui()).targets.find((t) => t.key === key)?.value ?? null;
  const now = await shown();
  if (now !== null && wanted(now)) return;
  await s.input.click(key);
  await s.input.key("Escape");
  await s.input.key("Home");
  let last: string | null = null;
  for (let step = 0; step < MAX_OPTIONS; step++) {
    const text = await shown();
    if (text !== null && wanted(text)) return;
    // The last option: Down no longer moves.
    if (step > 0 && text === last) break;
    last = text;
    await s.input.key("Down");
  }
  throw new ScenarioFailure(`${key} has no option ${what} (it shows ${JSON.stringify(last)})`);
}

/** Clicks the open dialog's labelled choice (a radio's or check box's label) whose text `wanted`
 *  accepts, as the acceptance page report lists them. */
export async function clickChoice(s: Session, what: string, wanted: (text: string) => boolean): Promise<void> {
  const choice = await s.until(`dialog choice ${what} shown`, async () => (await s.ui()).dialogChoices?.find((c) => wanted(c.text)), 10_000);
  await s.input.clickAt(choice);
}

/** Clicks the open dialog's button that shows `text` and has no automation key of its own. */
export async function clickDialogButton(s: Session, text: string): Promise<void> {
  const button = await s.until(`dialog button ${text} shown`, async () => (await s.ui()).targets.find((t) => t.key === "" && t.text.trim() === text && !t.off), 10_000);
  await s.input.clickAt(button);
}

/** Clicks `point` of the application window `label` (in that window's client coordinates), once
 *  the channel lists it shown. */
export async function clickInWindow(s: Session, label: string, point: { x: number; y: number }): Promise<void> {
  const window = await s.until(`window ${label} shown`, async () => (await s.windows()).find((w) => w.label === label && w.visible), 10_000);
  await s.input.clickInWindow(window, point);
}
