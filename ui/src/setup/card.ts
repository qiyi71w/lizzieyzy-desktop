// The 引擎设置 window's pages (KataGoAutoSetupDialog's sidebar cards) share this seam.
import type { WorkbenchView } from "../contract/generated";

/** What opened the window: for the performance and acceleration pages, the engine profile to
 *  optimize (MoreEngines "性能测试" passes the selected entry); for the packages page, the package
 *  to bring into view (总览's 在引擎包页查看). */
export interface SetupContext {
  engineId?: string;
  packageId?: string;
}

/** One card's content. `update` runs for every published view while the dialog is open. */
export interface SetupCard {
  element: HTMLElement;
  update(view: WorkbenchView): void;
  /** Called when the dialog closes. */
  dispose?(): void;
  /** Brings what `ctx` points at into view once the page shows. */
  reveal?(ctx: SetupContext): void;
}

/** A step's state: ready, missing (or not done yet), failed, or a plain fact. */
export type SetupTone = "ready" | "missing" | "failed" | "neutral";

/** Draws `el` as a 状态标签 in the tone of its state. */
export function tagged<T extends HTMLElement>(el: T, tone: SetupTone): T {
  el.className = `setup-tag ${tone}`;
  return el;
}
