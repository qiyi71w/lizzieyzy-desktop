// The relay between the main window and the 野狐棋谱 tab of the 在线棋谱 window (online.html). The
// main window owns the only workbench subscription and sends the tab its part of every view; the
// tab sends its commands itself (dispatch) and reports what it shows.
import type { FoxKifuView, Language } from "../contract/generated";

/** main → window: FoxKifuPayload. */
export const FOX_KIFU_DATA_EVENT = "fox-kifu-data";
/** window → main: FoxKifuInput. */
export const FOX_KIFU_INPUT_EVENT = "fox-kifu-input";

/** A 棋谱 table row's 胜负 mark as shown: the searched player's result and the mark's name. */
export interface PlayerResultMark {
  result: "won" | "lost";
  name: string;
}

export interface FoxKifuPayload {
  language: Language;
  /** Config.frameFontSize of this session. */
  frameFontSize: number;
  /** Function search's request for 打开棋谱后此窗口, by number, until the window says it located it. */
  locate: number | null;
  view: FoxKifuView;
}

/** What the acceptance probe reports for the window: its visible texts and controls. */
export interface FoxKifuReport {
  account: string;
  byUid: boolean;
  afterGet: number;
  currentUser: string;
  recent: string[];
  header: string[];
  /** Shown rows, cell texts in column order (the 胜负 and 打开 columns omitted), with their
   *  colour and the 胜负 cell's mark (null when empty). */
  rows: { cells: string[]; won: boolean; chessid: string; mark: PlayerResultMark | null }[];
  page: string;
  overlay: string | null;
  tableEnabled: boolean;
  message: string | null;
  /** The window's KifuProbe: focus, located control, type size and what is cut off. */
  focus: string;
  located: string | null;
  fontSize: string;
  clipped: string[];
  targets: { key: string; text: string; x: number; y: number; enabled: boolean }[];
  /** How many reports the window has sent, this one included (it sends none before a probe). */
  sent: number;
}

export type FoxKifuInput = { type: "ready" } | { type: "located"; request: number } | { type: "report"; report: FoxKifuReport };
