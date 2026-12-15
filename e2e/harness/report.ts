// The parts of the page's `ui` report (`uiReport` in ui/src/main.ts) the scenarios read. The
// report is the page's own description of what it shows; client coordinates are relative to the
// window's client area.

import type { PageErrors } from "./results.ts";

export interface Box {
  x: number;
  y: number;
  w: number;
  h: number;
}

/** A visible control: its automation key and the centre of its box. */
export interface Target {
  key: string;
  text: string;
  x: number;
  y: number;
  w: number;
  h: number;
  checked?: boolean;
  value?: string;
  disabled?: boolean;
  off?: boolean;
}

export interface UiReport {
  title: string;
  /** The view the page last applied. */
  view: { seq: number; node: number; document: number } | null;
  /** The page's window bar: its game text (players and file name). */
  windowBar: { game: string };
  dialogs: { title: string; body: string }[];
  targets: Target[];
  /** Candidates the main board draws. */
  candidateCount: number;
  /** Rows of the 选点列表 (candidate list). */
  tableRowCount: number;
  /** The candidates of the analysis the page last received (visits each). */
  candidates: { order: number; visits: number }[];
  display: {
    /** What the main board draws: the last move's marker (board point), none at the root. */
    board: { lastMoveMarker: { x: number; y: number } | null } | null;
    information: {
      /** The win-rate bar section as drawn; `bar` is null while it shows no split. */
      stat: { text: string; bar: { black: string; white: string } | null } | null;
    };
  };
  /** The win-rate graph as drawn: a point per move, in canvas coordinates within `client`. */
  graph: {
    client: Box;
    points: { move: number; node: number; x: number; y: number }[];
  } | null;
  /** Acceptance builds count the page's errors (src-tauri/src/acceptance_page.js). */
  pageErrors?: PageErrors;
}
