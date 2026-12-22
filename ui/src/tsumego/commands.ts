// 死活分析's, 局部研究's, 抓取死活题's and the problem pictures' entries of the command catalog
// (Menu.java 分析 menu, the 死活 toolbar button and its 自定义工具栏 check item, FunctionCatalog
// game.tsumego / game.local-study / menu.captureTsumeGo, and this product's menu.openTsumegoImage /
// menu.pasteTsumegoImage), their keys (Input.java VK_E / VK_T with Shift, Enter for 完成 in 改题,
// and Ctrl+V / Cmd+V reading a picture there), the capture overlay's results and the panel's view.
import { listen } from "@tauri-apps/api/event";
import { registerViewHandler, run, state } from "../app";
import { COMMANDS, type CommandEntry } from "../commands";
import type { CapturedProblem } from "../contract/generated";
import { message } from "../dialogs";
import { choosePlacement } from "../editing/commands";
import { product, t } from "../i18n";
import { refuseUnavailable } from "../availability";
import { pastesPictures } from "./calibration/source";
import { finishTsumegoEditing } from "./edit";
import { focusTsumegoPanel, refreshTsumegoPanel } from "./panel";
import { captureCurrent, captureDiscard, captureRecord, closeCaptureFrameIfUnavailable, openCaptureFrame, startCapture } from "./dialogs";
import { enterRefusal } from "./model";
import { enterProblem, openProblemPicture, pasteInEditing, pasteProblemPicture } from "./pictures";
import { studyFromProblem } from "./study";

/** 死活题: enters 死活分析 on the shown position (a local shape: 试下, analysing; an empty board: 改题;
 *  stones on all four edges: 局部研究, whose panel says how to mark a region). A board too small for
 *  any frame says why; a running session takes the keyboard to its panel. */
async function enterTsumego(): Promise<void> {
  if (state.view?.tsumego) {
    focusTsumegoPanel();
    return;
  }
  const r = await run({ type: "Tsumego", op: { op: "Enter" } });
  const refusal = r?.type === "TsumegoEntered" ? enterRefusal(r.outcome) : null;
  if (refusal) await message(t("Message.title"), product(refusal.key, ...refusal.args), "warning");
}

/** 局部研究: studies the shown position as it stands; a session on a problem switches to it, one
 *  already studying takes the keyboard to its panel. */
async function enterLocalStudy(): Promise<void> {
  const session = state.view?.tsumego;
  if (session?.mode === "Frame") await studyFromProblem();
  else if (session) focusTsumegoPanel();
  else await run({ type: "Tsumego", op: { op: "EnterLocalStudy" } });
}

Object.assign(COMMANDS, {
  "game.tsumego": { run: () => void enterTsumego() },
  "game.local-study": { run: () => void enterLocalStudy() },
  "menu.captureTsumeGo": { run: () => void openCaptureFrame() },
  "menu.openTsumegoImage": { run: () => void openProblemPicture() },
  "menu.pasteTsumegoImage": { run: () => void pasteProblemPicture() },
  // 自定义工具栏 > 死活 (show-tsume-go-menu).
  "menu.showTsumeGoMenu": {
    run: () => void run({ type: "SetTsumegoButtonShown", shown: !(state.view?.settings.tsumego.showButton ?? true) }),
    checked: () => state.view?.settings.tsumego.showButton ?? true,
  },
} satisfies Record<string, CommandEntry>);

/** Shift+E enters 死活分析, Shift+T starts the capture; Ctrl and Alt with E / T belong to other
 *  features first (Input.java:330-337, 642-651). On a record whose 棋类 cannot use them they say
 *  why instead (功能可用性表). In 改题 Enter is 完成, and Ctrl+V / Cmd+V calibrates a picture on the
 *  clipboard and pastes anything else as a game record. */
export function handleTsumegoKey(e: KeyboardEvent): boolean {
  if (e.key === "Enter" && !e.shiftKey && !e.ctrlKey && !e.metaKey && !e.altKey && state.view?.tsumego?.phase === "Editing") {
    if (!e.repeat) void finishTsumegoEditing();
    return true;
  }
  if (e.key.toUpperCase() === "V" && (e.ctrlKey || e.metaKey) && !e.altKey && pastesPictures(state.view?.tsumego)) {
    if (!e.repeat) void pasteInEditing();
    return true;
  }
  if (!e.shiftKey || e.ctrlKey || e.metaKey || e.altKey) return false;
  if (e.code === "KeyE") {
    if (!refuseUnavailable("game.tsumego")) void enterTsumego();
  } else if (e.code === "KeyT") {
    if (!refuseUnavailable("menu.captureTsumeGo")) void startCapture();
  } else return false;
  return true;
}

let wasTrying = false;
registerViewHandler((view) => {
  const session = view.tsumego;
  // Moves alternate whenever 试下 begins, whatever setup tool was on.
  const trying = session?.mode === "Frame" && session.phase === "Analyzing";
  if (trying && !wasTrying) choosePlacement("alternate", false);
  wasTrying = trying;
  refreshTsumegoPanel(view.tsumego);
  closeCaptureFrameIfUnavailable();
});

// CaptureTsumeGo.processStoneData: the captured stones become 原题面, played on at once (a session
// already running keeps the record it will restore). With another record open by then the problem
// is dropped. 灵敏度 tuned on the screen is kept for the next capture. A cancelled capture just
// ends: the instructions stay in 分析 > 抓取死活题.
void listen<{ problem: CapturedProblem; sensitivity: number }>("tsumego-capture-done", (e) => {
  if (captureCurrent?.() === false) return;
  const saved = state.view?.settings.tsumego.capture;
  if (saved && e.payload.sensitivity !== saved.sensitivity) void run({ type: "SetCaptureSensitivity", sensitivity: e.payload.sensitivity });
  void enterProblem(e.payload.problem, captureRecord, captureDiscard, "capture", captureCurrent);
});
// A record file dropped on the window while 死活分析 runs opens like 打开棋谱 (Rust hands the drop
// here), so leaving the session asks first when 原题面 is unsaved.
void listen<string>("tsumego-dropped-record", (e) => void run({ type: "OpenRecord", path: e.payload, source: "Drop" }));
