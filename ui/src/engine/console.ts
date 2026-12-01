// GTP 控制台 entries (视图 > 面板 > Gtp控制台, E, the function search, 跑谱贡献's 完整控制台, 等待分析's
// GTP控制台; LizzieFrame.toggleGtpConsole) and the commands typed into it. The shell owns the window
// (src-tauri gtp_console), its bounds and whether it opens again at start; this module shows and
// hides it, follows whether it is shown for the menu check and for what the core records, sends it
// the foreground engine's command list and runs what is sent from it.
import { invoke } from "@tauri-apps/api/core";
import { emitTo, listen } from "@tauri-apps/api/event";
import { registerViewHandler, run, state } from "../app";
import { frameMetrics } from "../appearance/state";
import type { WorkbenchView } from "../contract/generated";
import { dialogOpen, message } from "../dialogs";
import { errorText } from "../errorText";
import { language, t } from "../i18n";
import {
  CONSOLE_CLOSED_EVENT,
  CONSOLE_DATA_EVENT,
  CONSOLE_INPUT_EVENT,
  CONSOLE_LABEL,
  type ConsoleData,
  type ConsoleInput,
  type ConsolePayload,
  type ConsoleReport,
} from "./consoleModel";

let shown = false;
/** The window's page listens; what it was last sent ("" for nothing yet). */
let pageReady = false;
let lastSent = "";
let report: ConsoleReport | null = null;

export function consoleVisible(): boolean {
  return shown;
}

/** The core records what a hidden console misses only with `always-gtp`; hiding never stops the
 *  engine or clears the text. */
function setShown(visible: boolean): void {
  if (shown === visible) return;
  shown = visible;
  void run({ type: "SetConsoleVisible", visible });
}

function data(d: ConsoleData): void {
  void emitTo(CONSOLE_LABEL, CONSOLE_DATA_EVENT, d).catch(() => {});
}

/** Sends the page the language, the type size and the foreground engine's commands when they
 *  change. */
function relay(v: WorkbenchView | null): void {
  if (!pageReady) return;
  const view: ConsolePayload = { language: language(), frameFontSize: frameMetrics().frameFontSize, commands: v?.engine.foreground?.commands ?? [] };
  const text = JSON.stringify(view);
  if (text === lastSent) return;
  lastSent = text;
  data({ type: "view", view });
}

/** Opens the console, or shows it, brings it forward (also from minimized) and gives its command
 *  field the keyboard. Every entry that opens the console goes through here. */
export async function showConsole(): Promise<void> {
  try {
    await invoke("show_gtp_console", { title: t("GtpConsolePane.title") });
  } catch (error) {
    await message(t("GtpConsolePane.title"), errorText(error), "error");
    return;
  }
  setShown(true);
  data({ type: "focus" });
}

async function hideConsole(): Promise<void> {
  await invoke("hide_gtp_console");
  setShown(false);
}

/** LizzieFrame.toggleGtpConsole: the menu, E and the buttons hide the shown console and show a
 *  hidden one. */
export function toggleConsole(): Promise<void> {
  return shown ? hideConsole() : showConsole();
}

function input(i: ConsoleInput): void {
  switch (i.type) {
    case "ready":
      pageReady = true;
      lastSent = "";
      relay(state.view);
      break;
    case "send":
      // A Java modal dialog blocks the console too: nothing is sent until it closes.
      if (!dialogOpen()) void run({ type: "SendGtpCommand", command: i.command });
      break;
    case "hide":
      void hideConsole();
      break;
    case "report":
      report = i.report;
      break;
  }
}

/** Listens to the window and the shell; the console shown at the last exit opens again. */
export async function startConsole(): Promise<void> {
  await listen<ConsoleInput>(CONSOLE_INPUT_EVENT, (e) => input(e.payload));
  await listen(CONSOLE_CLOSED_EVENT, () => setShown(false));
  registerViewHandler(relay);
  // A console that cannot be opened again must not stop the start-up.
  const reopened = await invoke<boolean>("reopen_gtp_console", { title: t("GtpConsolePane.title") })
    .catch((e: unknown) => (console.error("reopening the GTP console failed", e), false));
  if (reopened) setShown(true);
}

/** What the acceptance probe reports: whether the console is shown and what its window last
 *  reported. */
export function consoleReport() {
  return { shown, window: report };
}
