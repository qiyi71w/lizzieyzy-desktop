// 独立棋局控制面板 (Controller.java) window ↔ main window contract. The window only shows its eight
// buttons and reports which one was pressed; the main window runs the browsing command.
import type { frameReport } from "../chrome/windowBar";
import type { Language } from "../contract/generated";

/** Main window → window: the session's UI language (i18n.setLanguage). */
export const CONTROL_DATA_EVENT = "control-panel-data";
/** Window → main window. */
export const CONTROL_INPUT_EVENT = "control-panel-input";
/** src-tauri control_panel CLOSED_EVENT: the panel's close box hid it. */
export const CONTROL_CLOSED_EVENT = "control-panel-closed";

export interface ControlPayload {
  language: Language;
}

/** The buttons in Java's GridLayout(4, 2) order. */
export type ControlButton = "first" | "last" | "back5" | "forward5" | "back1" | "forward1" | "backToMain" | "painting";

export interface ControlReport {
  frame: ReturnType<typeof frameReport>;
  /** The window's content size. */
  width: number;
  height: number;
  /** Each button as drawn, in the window's client coordinates: its text, centre and size, its
   *  content box (size less padding and border), its icon's box and, on a named button, its
   *  name's font size and box. */
  buttons: {
    key: string;
    text: string;
    x: number;
    y: number;
    width: number;
    height: number;
    content: { width: number; height: number };
    icon: Box;
    label: (Box & { fontSize: number }) | null;
  }[];
}

interface Box {
  x: number;
  y: number;
  width: number;
  height: number;
}

export type ControlInput =
  | { type: "ready" }
  | { type: "button"; button: ControlButton }
  | { type: "report"; report: ControlReport };
