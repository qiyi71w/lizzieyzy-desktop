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
    /** What the main board draws: the last move's marker (board point), none at the root;
     *  whether it draws the coordinates, and their labels (null without); the candidates (board
     *  point and texts, win rate first). */
    board: {
      lastMoveMarker: { x: number; y: number } | null;
      coordinates: boolean;
      coordinateLabels: { cols: string[]; rows: string[] } | null;
      candidates: { x: number; y: number; texts: string[] }[];
    } | null;
    information: {
      /** The win-rate bar section as drawn; `bar` is null while it shows no split. */
      stat: { text: string; bar: { black: string; white: string } | null } | null;
    };
  };
  /** The 规则面板 while it is open: the chosen rule set's id; null while closed. */
  rulesPanel: { selected: string | null } | null;
  /** The win-rate graph as drawn: a point per move, in canvas coordinates within `client`. */
  graph: {
    client: Box;
    points: { move: number; node: number; x: number; y: number }[];
  } | null;
  /** Acceptance builds count the page's errors (src-tauri/src/acceptance_page.js). */
  pageErrors?: PageErrors;
  /** Client geometry: the main board's first intersection and the distance between lines. */
  geometry: { board: { x: number; y: number; square: number } } | null;
  /** 黑白胜率大字: whether it is open, and its window's cards as drawn. */
  bigWinrate: { shown: boolean; window: { cards: { side: "black" | "white"; figure: { text: string } }[] } | null };
  /** GTP 控制台: whether it is shown, and what its window last reported: the protocol text's
   *  end and its controls (in the window's client coordinates). */
  gtpConsole: {
    shown: boolean;
    window: { tail: string; command: string; controls: { key: string; text: string; x: number; y: number; width: number; height: number }[] } | null;
  };
  /** 超级鹰眼's window: its title and what it last reported (its page, the list rows shown and its
   *  controls, in the window's client coordinates); null while closed. */
  hawkeye: {
    primary: { title: string; report: { topPage: number; rows: string[][]; targets: { key: string; text: string; x: number; y: number }[] } | null } | null;
  };
  /** Acceptance builds: the labelled choices of the open dialogs (src-tauri/src/acceptance_page.js). */
  dialogChoices?: { text: string; checked: boolean | null; x: number; y: number; w: number; h: number }[];
}
