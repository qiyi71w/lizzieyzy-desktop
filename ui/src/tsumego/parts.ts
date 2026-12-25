// What every part of the 死活分析 panel is built from: the capsule controls, the names of points, the
// panel's own state between two views, and what it asks of the window it stands in.
import { run, state } from "../app";
import type { BoardSize, CommandResult, Point, TsumegoCommand, TsumegoSessionView } from "../contract/generated";
import { icon, type IconName } from "../design/icons";
import { product } from "../i18n";
import { coordinateLabels } from "../workbench/paint";
import { frameFailureMessage, type ProductMessage } from "./validation";
import "./text";

/** A part of the panel: mounted once, then shown for each view, so focus and drafts stay. */
export interface Part {
  el: HTMLElement;
  show(s: TsumegoSessionView): void;
}

export const ui = {
  /** 试下's second page (验证与围墙) instead of the first. */
  second: false,
  /** The open menu of the bottom row. */
  menu: null as string | null,
  /** What the last action of the panel said until the next. */
  note: null as ProductMessage | null,
};

/** What the parts need of the window around them; panel.ts binds it. */
export const shell = {
  /** Shows the parts for the current view again. */
  repaint: () => {},
  /** The board draws something else because of the panel. */
  boardChanged: () => {},
  /** Moves the keyboard to a control of the panel. */
  focus: (_key: string) => {},
  /** Whether `field` holds text typed in the panel's own window and not yet entered. */
  typing: (_field: HTMLInputElement) => false,
  /** What was typed in `field` was taken, or gave way to the number in use. Whatever part does that
   *  says so, for typed text it does not know of would come back or be taken again. */
  settled: (_field: HTMLInputElement) => {},
};

export function send(op: TsumegoCommand): Promise<CommandResult | null> {
  return run({ type: "Tsumego", op });
}

/** Sends a change to the problem or its wall, and notes why there is no wall or, as `cleared`,
 *  that the trial moves went. */
export async function change(op: TsumegoCommand, cleared = "tsumegoTrialCleared"): Promise<CommandResult | null> {
  ui.note = null;
  const r = await send(op);
  if (r?.type === "TsumegoNotFramed") ui.note = frameFailureMessage(r.reason);
  else if ((r?.type === "TsumegoFrameApplied" || r?.type === "TsumegoRestarted") && r.variations_reset) ui.note = { key: cleared, args: [] };
  shell.repaint();
  return r;
}

export function box(className: string, ...children: (Node | string)[]): HTMLElement {
  const e = document.createElement("div");
  e.className = className;
  e.append(...children);
  return e;
}

export function text(className: string, value = ""): HTMLElement {
  const e = document.createElement("span");
  e.className = className;
  e.textContent = value;
  return e;
}

/** Never seen or read out: only takes its room. */
export function unseen(el: HTMLElement): HTMLElement {
  el.classList.add("ts-unseen");
  el.setAttribute("aria-hidden", "true");
  return el;
}

/** A titled part of a page. */
export function section(title: string, ...children: HTMLElement[]): HTMLElement {
  const head = box("ts-heading", title);
  head.setAttribute("role", "heading");
  head.setAttribute("aria-level", "2");
  return box("ts-section", head, ...children);
}

/** A native button, which a click does not focus. */
export function button(key: string, className: string, act?: () => void): HTMLButtonElement {
  const b = document.createElement("button");
  b.type = "button";
  b.className = className;
  b.dataset.key = key;
  b.addEventListener("mousedown", (e) => e.preventDefault());
  if (act) b.addEventListener("click", act);
  return b;
}

/** A capsule segment. */
export function segment(key: string, label: string, act?: () => void, title = ""): HTMLButtonElement {
  const b = button(key, "tb-pill", act);
  b.textContent = label;
  if (title) b.title = title;
  return b;
}

export function iconSegment(key: string, name: IconName, label: string, act?: () => void): HTMLButtonElement {
  const b = button(key, "tb-icon", act);
  b.title = label;
  b.setAttribute("aria-label", label);
  b.append(icon(name));
  return b;
}

export function capsule(name: string, label: string, ...items: HTMLElement[]): HTMLElement {
  const cap = document.createElement("span");
  cap.className = "tb-cap";
  cap.dataset.name = name;
  if (label) {
    cap.setAttribute("role", "group");
    cap.setAttribute("aria-label", label);
  }
  cap.append(...items);
  return cap;
}

export function caption(label: string): HTMLElement {
  const group = document.createElement("span");
  group.className = "tb-group";
  group.append(text("tb-label", label));
  return group;
}

export function setText(e: HTMLElement, value: string): void {
  if (e.textContent !== value) e.textContent = value;
}

export function setOn(b: HTMLButtonElement, on: boolean): void {
  b.classList.toggle("on", on);
  b.setAttribute("aria-pressed", String(on));
}

/** Greyed but still a Tab stop (DESIGN.md: unavailable buttons are aria-disabled). */
export function greyed(b: HTMLButtonElement, off: boolean): void {
  b.classList.toggle("disabled", off);
  b.setAttribute("aria-disabled", String(off));
}

/** An option as a capsule: its name, then one segment per choice. */
export function choices<T extends string>(key: string, label: string, options: [T, string][], pick: (value: T) => void) {
  const buttons = options.map(([value, name]) => segment(`${key}.${value}`, name, () => pick(value)));
  return {
    el: capsule(key, label, caption(label), ...buttons),
    set: (value: T) => buttons.forEach((b, k) => setOn(b, options[k][0] === value)),
  };
}

/** Notes that say how to go on or what was done; the others warn. */
const GUIDES: Record<string, true> = {
  tsumegoTrialCleared: true, tsumegoMovesHidden: true, tsumegoStudyHint: true, tsumegoStudyRestarted: true,
  tsumegoNoLocal: true, tsumegoWithoutEngine: true, tsumegoEngineFirst: true, tsumegoWaiting: true, tsumegoPressStart: true,
};

/** Notes under a part, replaced only when they change. */
export function noteList(name: string) {
  const el = box("ts-notes");
  el.dataset.name = name;
  el.setAttribute("role", "status");
  let shown = "";
  return {
    el,
    show(notes: ProductMessage[]): void {
      const next = JSON.stringify(notes);
      if (next === shown) return;
      shown = next;
      el.replaceChildren(...notes.map((n) => text(Object.hasOwn(GUIDES, n.key) ? "ts-note" : "ts-note warning", product(n.key, ...n.args))));
    },
  };
}

let pointLabels: { key: string; cols: string[]; rows: string[] } | undefined;

/** Names points as the board's own labels do; `key` changes with the names. */
export function pointNames({ width, height }: BoardSize) {
  const style = state.view?.settings.display.coordinateStyle ?? "Normal";
  const key = `${style}/${width}/${height}`;
  if (pointLabels?.key !== key) pointLabels = { key, ...coordinateLabels(style, width, height) };
  const { cols, rows } = pointLabels;
  return { key, name: ({ x, y }: Point) => /^\d/.test(cols[x]) ? `(${cols[x]}, ${rows[y]})` : `${cols[x]}${rows[y]}` };
}
