// 腾讯棋谱 entries (同步 > 腾讯棋谱 and the toolbar's 腾讯棋谱 button; `openTencentKifu`), function
// search's 打开棋谱后此窗口 and the relay to the 在线棋谱 window's 腾讯 tab. The core owns the search
// and its list; the tab shows them.
import { emitTo, listen } from "@tauri-apps/api/event";
import { registerViewHandler, run, state } from "../app";
import { frameMetrics } from "../appearance/state";
import { COMMANDS, type CommandEntry } from "../commands";
import { afterGetRequest } from "../foxkifu/afterGet";
import type { WorkbenchView } from "../contract/generated";
import { language } from "../i18n";
import { ONLINE_LABEL } from "../online/model";
import { openOnlineWindow } from "../online/open";
import {
  TENCENT_KIFU_DATA_EVENT,
  TENCENT_KIFU_INPUT_EVENT,
  type TencentKifuInput,
  type TencentKifuPayload,
  type TencentKifuReport,
} from "./model";

let lastSent = "";
let report: TencentKifuReport | null = null;
let opening = false;

/** openTencentKifu: the window comes up (or forward) at 腾讯 and browsing may preload the analysis
 *  engine. */
export async function openTencentKifu(): Promise<void> {
  if (opening) return;
  opening = true;
  try {
    await run({ type: "TencentKifu", op: { type: "Open" } });
    await openOnlineWindow("tencent");
  } finally {
    opening = false;
  }
}

/** Function search's 打开棋谱后此窗口: the window comes up with that choice located, unchanged. */
const afterGet = afterGetRequest(openTencentKifu, () => {
  if (state.view) relay(state.view);
});

function relay(v: WorkbenchView): void {
  const payload: TencentKifuPayload = { language: language(), frameFontSize: frameMetrics().frameFontSize, locate: afterGet.request, view: v.tencent_kifu };
  const text = JSON.stringify(payload);
  if (text === lastSent) return;
  lastSent = text;
  void emitTo(ONLINE_LABEL, TENCENT_KIFU_DATA_EVENT, payload);
}

registerViewHandler(relay);

/** Listens to the window: a (re)loaded page asks for the current state. */
export async function startTencentKifu(): Promise<void> {
  await listen<TencentKifuInput>(TENCENT_KIFU_INPUT_EVENT, (e) => {
    if (e.payload.type === "ready") {
      lastSent = "";
      if (state.view) relay(state.view);
    } else if (e.payload.type === "located") {
      afterGet.located(e.payload.request);
    } else report = e.payload.report;
  });
}

/** What the acceptance probe reports: what the window last showed. */
export function tencentKifuReport() {
  return report;
}

Object.assign(COMMANDS, {
  "menu.tencentKifu": { run: () => void openTencentKifu() },
  "tencent.after-get": { run: () => void afterGet.locate(), locate: () => afterGet.locate() },
} satisfies Record<string, CommandEntry>);
