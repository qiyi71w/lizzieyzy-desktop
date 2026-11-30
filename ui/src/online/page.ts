// What the 在线棋谱 window (online/window.ts) and the page of each of its tabs give each other.

/** The window's side of one tab. */
export interface PageHost {
  /** The tab's panel, which the page fills. */
  root: HTMLElement;
  /** Brings the window forward at this tab, also from minimized or closed (a search's or a
   *  download's progress, showProgressNotice → presentWindow). */
  reveal(): void;
}

/** The page's side: `shown` runs each time its tab comes into view, with `focus` when an entry
 *  (menu, toolbar, shortcut, function search) opened the window there, so the page puts the focus
 *  on its first field. `chosen` runs first when the user picks the tab in the tab row, for a page
 *  whose entry does more than show it: what the entry does before opening the window. */
export interface OnlinePage {
  shown(focus: boolean): void;
  chosen?(): void;
}
