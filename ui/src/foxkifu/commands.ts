// 野狐棋谱 entries (同步 > 野狐棋谱, the toolbar's 野狐棋谱 button and the bottom 同步 popup;
// `openFoxReq`), function search's 打开棋谱后此窗口 and the relay to the 在线棋谱 window's 野狐 tab.
// The core owns the search and its list; the tab shows them.
import { emitTo, listen } from "@tauri-apps/api/event";
import { registerViewHandler, run, state } from "../app";
import { frameMetrics } from "../appearance/state";
import { COMMANDS, type CommandEntry } from "../commands";
import type { WorkbenchView } from "../contract/generated";
import { language } from "../i18n";
import { ONLINE_LABEL } from "../online/model";
import { openOnlineWindow } from "../online/open";
import { afterGetRequest } from "./afterGet";
import { FOX_KIFU_DATA_EVENT, FOX_KIFU_INPUT_EVENT, type FoxKifuInput, type FoxKifuPayload, type FoxKifuReport } from "./model";

let lastSent = "";
let report: FoxKifuReport | null = null;
let opening = false;

/** openFoxReq: the window comes up (or forward) at 野狐 and browsing may preload the analysis
 *  engine. */
export async function openFoxKifu(): Promise<void> {
  if (opening) return;
  opening = true;
  try {
    await run({ type: "FoxKifu", op: { type: "Open" } });
    await openOnlineWindow("fox");
  } finally {
    opening = false;
  }
}

/** Function search's 打开棋谱后此窗口: the window comes up with that choice located, unchanged. */
const afterGet = afterGetRequest(openFoxKifu, () => {
  if (state.view) relay(state.view);
});

function relay(v: WorkbenchView): void {
  const payload: FoxKifuPayload = { language: language(), frameFontSize: frameMetrics().frameFontSize, locate: afterGet.request, view: v.fox_kifu };
  const text = JSON.stringify(payload);
  if (text === lastSent) return;
  lastSent = text;
  void emitTo(ONLINE_LABEL, FOX_KIFU_DATA_EVENT, payload);
}

registerViewHandler(relay);

/** Listens to the window: a (re)loaded page asks for the current state. */
export async function startFoxKifu(): Promise<void> {
  await listen<FoxKifuInput>(FOX_KIFU_INPUT_EVENT, (e) => {
    if (e.payload.type === "ready") {
      lastSent = "";
      if (state.view) relay(state.view);
    } else if (e.payload.type === "located") {
      afterGet.located(e.payload.request);
    } else report = e.payload.report;
  });
}

/** What the acceptance probe reports: what the window last showed. */
export function foxKifuReport() {
  return report;
}

Object.assign(COMMANDS, {
  "menu.foxKifu": { run: () => void openFoxKifu() },
  "fox.after-get": { run: () => void afterGet.locate(), locate: () => afterGet.locate() },
} satisfies Record<string, CommandEntry>);
