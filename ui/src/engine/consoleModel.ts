// GTP 控制台 window ↔ main window contract. The window reads the console lines from the core itself
// (engine_console, the engine-console event); the main window sends it the session's language and
// type size and the foreground engine's commands, and runs the commands sent from it.
import type { frameReport } from "../chrome/windowBar";
import type { Language } from "../contract/generated";

/** src-tauri gtp_console::LABEL. */
export const CONSOLE_LABEL = "gtp-console";
/** Main window → window. */
export const CONSOLE_DATA_EVENT = "gtp-console-data";
/** Window → main window. */
export const CONSOLE_INPUT_EVENT = "gtp-console-input";
/** src-tauri gtp_console CLOSED_EVENT: the console's close box hid it. */
export const CONSOLE_CLOSED_EVENT = "gtp-console-closed";

export interface ConsolePayload {
  language: Language;
  /** 界面字体大小 (applyTypeSizes). */
  frameFontSize: number;
  /** The foreground engine's `list_commands` (常用命令), empty without one. */
  commands: string[];
}

export type ConsoleData =
  | { type: "view"; view: ConsolePayload }
  /** The console was opened or shown: the command field takes the keyboard. */
  | { type: "focus" };

export interface ConsoleReport {
  /** The window's content size. */
  width: number;
  height: number;
  frame: ReturnType<typeof frameReport>;
  /** The output's last characters and how many lines it holds. */
  tail: string;
  lines: number;
  /** The command field's text, the command list's entries and the focused control's key. */
  command: string;
  commands: string[];
  focused: string | null;
  /** The output and each control as laid out (window client coordinates) with its text. */
  controls: { key: string; text: string; x: number; y: number; width: number; height: number }[];
}

export type ConsoleInput =
  | { type: "ready" }
  | { type: "send"; command: string }
  /** Escape. */
  | { type: "hide" }
  | { type: "report"; report: ConsoleReport };
