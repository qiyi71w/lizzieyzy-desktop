// The 引擎设置 window's pages (KataGoAutoSetupDialog's sidebar cards) share this seam.
import type { WorkbenchView } from "../contract/generated";

/** What opened the window: for the performance and acceleration pages, the engine profile to
 *  optimize (引擎列表's 性能检测 passes the selected entry); for the engine list, the entry to
 *  select (a remote engine that failed to connect); for the packages page, the package to bring
 *  into view (总览's 在引擎包页查看). */
export interface SetupContext {
  engineId?: string;
  packageId?: string;
}

/** One card's content. `update` runs for every published view while the page shows. */
export interface SetupCard {
  element: HTMLElement;
  update(view: WorkbenchView): void;
  /** Called when the dialog closes. */
  dispose?(): void;
  /** Brings what `ctx` points at into view once the page shows. */
  reveal?(ctx: SetupContext): void;
  /** The page's part of the window's footer while it shows: its status line (empty for the
   *  window's own) and the buttons that end its draft. */
  footer?: { status(): string; primary: HTMLElement; others: HTMLElement[] };
  /** The page holds changes not saved yet: before the window closes it shows the page and asks
   *  `settle`, which saves or drops them, or returns false to keep the window open. */
  unsaved?(): boolean;
  settle?(): Promise<boolean>;
}

/** A step's state: ready, missing (or not done yet), failed, or a plain fact. */
export type SetupTone = "ready" | "missing" | "failed" | "neutral";

/** Draws `el` as a 状态标签 in the tone of its state. */
export function tagged<T extends HTMLElement>(el: T, tone: SetupTone): T {
  el.className = `setup-tag ${tone}`;
  return el;
}
