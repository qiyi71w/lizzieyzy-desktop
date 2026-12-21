// 抓取死活题's instructions (CaptureTsumeGoFrame.java) and its 参数设置 (CaptureTsumeGoSettings.java),
// both with this product's 抓取前隐藏主窗口, and LizzieFrame.startCaptureTsumeGo. Rust owns the
// saved settings and reads the captured problem, which goes into 死活分析's 编题态 (commands.ts);
// these windows hold only their drafts.
import { invoke } from "@tauri-apps/api/core";
import { run, shownRecord, state } from "../app";
import { gameTypeReason } from "../availability";
import { errorText } from "../errorText";
import { closeBox, formPanel, message } from "../dialogs";
import { parseJavaInt } from "../display/dialogs";
import { button, checkbox, footer, primaryButton, row, switchRow } from "../engine/controls";
import { product, registerProduct, t } from "../i18n";
import { messageNoModal } from "../match/dialogs";
import type { TsumegoProblemTag } from "../contract/generated";
import { checkReplace } from "./pictures";
import { currentToolConfirmation } from "./floating";
import { CAPTURE_DEFAULTS, CAPTURE_FIELDS, checkCaptureSettings, type CaptureField } from "./calibration/source";
import "./calibration/text";
import "./tsumego.css";

// The macOS hint names the path in each language's own System Settings (macOS 15 and later). The
// instructions' steps are the shared calibration's: a grid found goes straight to the corners;
// otherwise three points mark it, as the pictures show.
registerProduct({
  ZhCn: {
    tsumegoCaptureStartFailed: "未能开始抓取死活题。",
    tsumegoCaptureMacPermission: "抓取死活题需要录屏权限。\n请在 系统设置 → 隐私与安全 → 录屏与系统录音 中允许本应用。",
    captureGuideIntro: "开始抓取后，能在屏幕上自动找到棋盘网格时会直接显示网格，从第 4 步开始；找不到时按下面的步骤标出网格。",
    captureGuideCorner: "第 1 步：点击题目区域一角的交叉点。",
    captureGuideDiagonal: "第 2 步：点击斜对角紧挨着的交叉点，定出格子大小和题目方向。",
    captureGuideExtent: "第 3 步：移到题目区域的对角，网格与棋盘线对齐后点击。",
    captureGuideAdjust: "第 4 步：拖动四角的方块让网格线压住棋盘线，再点「导入题面」或按 Enter。题目进入死活分析的编题，可以先核对、修改棋子。",
  },
  ZhTw: {
    tsumegoCaptureStartFailed: "未能開始抓取死活題。",
    tsumegoCaptureMacPermission: "抓取死活題需要螢幕錄影權限。\n請在 系統設定 → 隱私權與安全性 → 螢幕與系統錄音 中允許本應用程式。",
    captureGuideIntro: "開始抓取後，能在螢幕上自動找到棋盤網格時會直接顯示網格，從第 4 步開始；找不到時按下面的步驟標出網格。",
    captureGuideCorner: "第 1 步：點擊題目區域一角的交叉點。",
    captureGuideDiagonal: "第 2 步：點擊斜對角緊鄰的交叉點，定出格子大小和題目方向。",
    captureGuideExtent: "第 3 步：移到題目區域的對角，網格與棋盤線對齊後點擊。",
    captureGuideAdjust: "第 4 步：拖動四角的方塊讓網格線壓住棋盤線，再點「匯入題面」或按 Enter。題目進入死活分析的編題，可以先核對、修改棋子。",
  },
  EnUs: {
    tsumegoCaptureStartFailed: "Could not start capturing a tsumego.",
    tsumegoCaptureMacPermission: "Capturing a tsumego needs permission to record the screen.\nAllow this app in System Settings → Privacy & Security → Screen & System Audio Recording.",
    captureGuideIntro: "When the capture starts, a board grid found on the screen is shown right away: go on from step 4. Otherwise mark the grid with the steps below.",
    captureGuideCorner: "Step 1: Click the intersection at one corner of the problem area.",
    captureGuideDiagonal: "Step 2: Click the next intersection diagonally, which sets the square size and the problem's direction.",
    captureGuideExtent: "Step 3: Move to the opposite corner of the problem area and click when the grid lines up.",
    captureGuideAdjust: "Step 4: Drag the corner squares until the grid lies on the board's lines, then click Import problem or press Enter. The problem opens in tsumego analysis to edit, so you can check and fix its stones first.",
  },
  JaJp: {
    tsumegoCaptureStartFailed: "詰碁のキャプチャーを開始できませんでした。",
    tsumegoCaptureMacPermission: "詰碁をキャプチャーするには画面収録の許可が必要です。\nシステム設定 → プライバシーとセキュリティ → 画面収録とシステムオーディオ録音 で、このアプリを許可してください。",
    captureGuideIntro: "キャプチャーを始めると、画面上で盤の格子を自動で見つけた場合はすぐに格子が表示され、手順 4 から進めます。見つからない場合は次の手順で格子を指定します。",
    captureGuideCorner: "手順 1：問題範囲の隅にある交点をクリックします。",
    captureGuideDiagonal: "手順 2：斜め隣の交点をクリックして、マスの大きさと問題の向きを決めます。",
    captureGuideExtent: "手順 3：問題範囲の反対の隅まで動かし、格子が線に合ったらクリックします。",
    captureGuideAdjust: "手順 4：四隅の四角をドラッグして格子を盤の線に重ね、「問題図に取り込む」をクリックするか Enter を押します。問題図は詰碁解析の編集で開くので、先に石を確かめて直せます。",
  },
  KoKr: {
    tsumegoCaptureStartFailed: "사활 화면 캡처를 시작하지 못했습니다.",
    tsumegoCaptureMacPermission: "사활 화면 캡처에는 화면 기록 권한이 필요합니다.\n시스템 설정 → 개인정보 보호 및 보안 → 화면 및 시스템 오디오 녹음에서 이 앱을 허용하세요.",
    captureGuideIntro: "캡처를 시작하면 화면에서 바둑판 격자를 자동으로 찾은 경우 바로 격자가 표시되고 4단계부터 이어집니다. 찾지 못하면 아래 단계로 격자를 지정합니다.",
    captureGuideCorner: "1단계: 문제 영역 한쪽 귀의 교차점을 클릭합니다.",
    captureGuideDiagonal: "2단계: 대각선으로 바로 옆 교차점을 클릭해 칸 크기와 문제 방향을 정합니다.",
    captureGuideExtent: "3단계: 문제 영역의 반대쪽 귀로 옮겨 격자가 선에 맞으면 클릭합니다.",
    captureGuideAdjust: "4단계: 네 귀의 사각형을 끌어 격자를 바둑판 선에 맞춘 뒤 '문제로 가져오기'를 클릭하거나 Enter를 누릅니다. 문제는 사활 분석의 편집으로 열리므로 먼저 돌을 확인하고 고칠 수 있습니다.",
  },
  ThTh: {
    tsumegoCaptureStartFailed: "เริ่มจับสึเมโกะไม่ได้",
    tsumegoCaptureMacPermission: "การจับภาพสึเมโกะต้องได้รับสิทธิ์บันทึกหน้าจอ\nอนุญาตแอปนี้ได้ที่ การตั้งค่าระบบ → ความเป็นส่วนตัวและความปลอดภัย → การบันทึกหน้าจอและเสียงระบบ",
    captureGuideIntro: "เมื่อเริ่มจับภาพ หากพบตารางกระดานบนหน้าจอโดยอัตโนมัติ ตารางจะแสดงทันทีและทำต่อจากขั้นที่ 4 หากไม่พบ ให้กำหนดตารางตามขั้นด้านล่าง",
    captureGuideCorner: "ขั้นที่ 1: คลิกจุดตัดที่มุมหนึ่งของพื้นที่โจทย์",
    captureGuideDiagonal: "ขั้นที่ 2: คลิกจุดตัดถัดไปในแนวทแยง เพื่อกำหนดขนาดช่องและทิศของโจทย์",
    captureGuideExtent: "ขั้นที่ 3: เลื่อนไปมุมตรงข้ามของพื้นที่โจทย์ แล้วคลิกเมื่อตารางตรงกับเส้น",
    captureGuideAdjust: "ขั้นที่ 4: ลากสี่เหลี่ยมที่มุมให้ตารางทับเส้นกระดาน แล้วคลิก \"นำเข้าโจทย์\" หรือกด Enter โจทย์จะเปิดในส่วนแก้โจทย์ของวิเคราะห์สึเมโกะ จึงตรวจและแก้หมากได้ก่อน",
  },
});

function el<K extends keyof HTMLElementTagNameMap>(tag: K, cls = "", text = ""): HTMLElementTagNameMap[K] {
  const e = document.createElement(tag);
  if (cls) e.className = cls;
  if (text) e.textContent = text;
  return e;
}

/** IntDocument: an insertion is taken only when the whole text then parses as an int
 *  (Integer.parseInt); removals are always taken. Typing over a selection removes it first. */
function intDocument(field: HTMLInputElement): void {
  let kept = field.value;
  field.addEventListener("beforeinput", (e) => {
    if (!e.inputType.startsWith("insert") || e.inputType === "insertCompositionText") return;
    const inserted = e.data ?? e.dataTransfer?.getData("text/plain") ?? "";
    const start = field.selectionStart ?? field.value.length;
    const end = field.selectionEnd ?? start;
    const next = field.value.slice(0, start) + inserted + field.value.slice(end);
    if (parseJavaInt(next) !== null) return;
    e.preventDefault();
    if (end > start) {
      field.setRangeText("", start, end, "end");
      kept = field.value;
    }
  });
  // The input method's text cannot be refused before it lands: take it back afterwards.
  field.addEventListener("input", (e) => {
    const insert = (e as InputEvent).inputType?.startsWith("insert") ?? false;
    if (insert && parseJavaInt(field.value) === null) field.value = kept;
    else kept = field.value;
  });
}

function intField(value: number, key: string): HTMLInputElement {
  const field = el("input");
  field.type = "text";
  field.inputMode = "numeric";
  field.value = String(value);
  field.dataset.key = key;
  intDocument(field);
  return field;
}

/** A window of its own (JFrame) inside the workbench: non-modal, above the workbench and below
 *  modal dialogs, the dialog frame with the close box in its title; Escape in the window is the
 *  close box. `body` follows the title and scrolls under it; its footer is the window's button
 *  row. */
function windowBox(title: string, cls: string, close: () => void): { box: HTMLDivElement; body: HTMLDivElement } {
  const box = el("div", `modal-box engine-dialog tsumego-window ${cls}`);
  box.setAttribute("role", "dialog");
  box.setAttribute("aria-label", title);
  // Usable while WaitForAnalysis disables the main window, like the Java window.
  box.dataset.freeWindow = "";
  const head = el("div", "modal-title tsumego-title", title);
  const x = closeBox(close);
  x.dataset.key = `${cls}.close`;
  head.append(x);
  const body = el("div", "tsumego-body");
  box.append(head, body);
  box.addEventListener("keydown", (e) => {
    if (e.key !== "Escape" || e.isComposing) return;
    e.preventDefault();
    e.stopPropagation();
    close();
  });
  return { box, body };
}

let captureWindow: HTMLElement | null = null;

/** 抓取前隐藏主窗口 in the open instructions window. */
let frameHide: HTMLInputElement | null = null;

function closeCaptureFrame(): void {
  captureWindow?.remove();
  captureWindow = null;
  frameHide = null;
}

/** The instructions window goes once the record shown cannot be captured for (a Gomoku record):
 *  the entries that open it are greyed with the reason. */
export function closeCaptureFrameIfUnavailable(): void {
  if (captureWindow && gameTypeReason("menu.captureTsumeGo")) closeCaptureFrame();
}

/** 抓取前隐藏主窗口 as a capture would take it now, and as it is while the user has not chosen
 *  (one picture of the screen: on; one per display: off). */
function hideMainWindow(): Promise<{ hide: boolean; by_default: boolean }> {
  return invoke("tsumego_capture_hide_main");
}

/** LizzieFrame.openCaptureTsumego: the instructions window at (20, 20), always above the
 *  workbench; an open one is replaced. 抓取前隐藏主窗口 under the steps is saved when switched. */
export async function openCaptureFrame(): Promise<void> {
  const hidden = await hideMainWindow();
  closeCaptureFrame();
  const { box, body } = windowBox(t("CaptureTsumeGoFrame.title"), "capture-frame", closeCaptureFrame);
  box.dataset.key = "capture.frame";
  box.tabIndex = -1;
  const grid = el("div", "capture-grid");
  grid.append(el("div", "capture-note", product("captureGuideIntro")));
  const steps = [product("captureGuideCorner"), product("captureGuideDiagonal"), product("captureGuideExtent")];
  steps.forEach((step, i) => {
    const picture = el("img");
    picture.src = `/assets/capture${i + 1}.png`;
    picture.alt = "";
    grid.append(el("div", "capture-step", step), picture);
  });
  grid.append(el("div", "capture-note", product("captureGuideAdjust")));
  const hide = checkbox(product("captureHideMain"), hidden.hide);
  hide.input.dataset.key = "capture.hideMain";
  frameHide = hide.input;
  const hint = el("div", "engine-hint", product("captureHideMainTip"));
  hint.id = "capture-hide-main-tip";
  hide.input.setAttribute("aria-describedby", hint.id);
  hide.input.addEventListener("change", () => void run({ type: "SetCaptureHideMainWindow", hide: hide.input.checked }));
  const hideRow = el("div", "capture-hide");
  hideRow.append(hide.label, hint);
  const settings = button(t("CaptureTsumeGoFrame.btnSettings"), () => void openCaptureSettings());
  settings.dataset.key = "capture.settings";
  const start = primaryButton(t("CaptureTsumeGoFrame.btnStart"), () => void startCapture());
  start.dataset.key = "capture.start";
  body.append(grid, hideRow);
  // 参数设置 and the tip leave the window open; 开始抓取 hides it.
  footer(body, { start: [settings, el("span", "engine-hint", t("CaptureTsumeGoFrame.lblTip"))], primary: start });
  box.addEventListener("keydown", (e) => {
    e.stopPropagation();
    if (e.code === "KeyT" && e.shiftKey) {
      e.preventDefault();
      void startCapture();
    }
  });
  document.body.append(box);
  captureWindow = box;
  box.focus();
}

/** A Java label as a row name: without its trailing colon. */
const named = (text: string) => text.replace(/\s*[:：]\s*$/, "");

/** 参数设置 over the instructions window: five IntDocument fields, 灵敏度 and 抓取前隐藏主窗口 as one
 *  group of rows. 确定 saves them all and closes when each number is a whole number in its range;
 *  else it names the first that is not with its range and leaves the window open on that field.
 *  恢复默认 puts the defaults in the fields, and gives 抓取前隐藏主窗口 back to the displays, saved
 *  by 确定 like a typed value. */
async function openCaptureSettings(): Promise<void> {
  const saved = state.view?.settings.tsumego.capture;
  if (!saved) return;
  const hidden = await hideMainWindow();
  const body = el("div", "capture-settings");
  const names: Record<CaptureField, string> = {
    blackOffset: named(t("CaptureTsumeGoSettings.lblBlackOffset")),
    whiteOffset: named(t("CaptureTsumeGoSettings.lblWhiteOffset")),
    blackPercent: named(t("CaptureTsumeGoSettings.lblBlackPercent")),
    whitePercent: named(t("CaptureTsumeGoSettings.lblWhitePercent")),
    grayOffset: named(t("CaptureTsumeGoSettings.lblGrayOffset")),
    sensitivity: product("calibSensitivity"),
  };
  const fields = {} as Record<CaptureField, HTMLInputElement>;
  for (const { field } of CAPTURE_FIELDS) {
    fields[field] = intField(saved[field], `capture.${field}`);
    row(body, names[field], field === "sensitivity" ? product("calibSensitivityTip") : "", fields[field]);
  }
  const chosen = state.view?.settings.tsumego.hideMainWindow ?? null;
  const hideMain = switchRow(body, product("captureHideMain"), product("captureHideMainTip"), hidden.hide).input;
  hideMain.dataset.key = "capture.settingsHideMain";
  /** Until switched, 抓取前隐藏主窗口 stays as chosen, or follows the displays when never chosen. */
  let hideDraft: boolean | null = chosen;
  hideMain.addEventListener("change", () => (hideDraft = hideMain.checked));
  const dialog = formPanel(t("CaptureTsumeGoSettings.title"), body);
  const confirm = primaryButton(t("CaptureTsumeGoSettings.btnConfirm"), async () => {
    const typed = Object.fromEntries(CAPTURE_FIELDS.map(({ field }) => [field, fields[field].value])) as Record<CaptureField, string>;
    const checked = checkCaptureSettings(typed, parseJavaInt);
    if (!checked.ok) {
      await message(t("Message.title"), product("captureRange", names[checked.field], checked.min, checked.max), "warning");
      fields[checked.field].focus();
      fields[checked.field].select();
      return;
    }
    void run({ type: "SetCaptureSettings", settings: checked.settings });
    if (hideDraft !== chosen) {
      await run({ type: "SetCaptureHideMainWindow", hide: hideDraft });
      // The instructions window under it shows the new choice.
      if (frameHide) frameHide.checked = (await hideMainWindow()).hide;
    }
    await dialog.close();
  });
  confirm.dataset.key = "capture.settingsConfirm";
  const cancel = button(t("CaptureTsumeGoSettings.btnCancel"), () => void dialog.close());
  cancel.dataset.key = "capture.settingsCancel";
  const restore = button(product("captureRestoreDefaults"), () => {
    for (const { field } of CAPTURE_FIELDS) fields[field].value = String(CAPTURE_DEFAULTS[field]);
    hideMain.checked = hidden.by_default;
    hideDraft = null;
  });
  restore.dataset.key = "capture.settingsDefaults";
  footer(body, { start: [restore], primary: confirm, cancel });
  await dialog.closed;
}

let macHintShown = false;

/** The record shown when the capture running now, or the last one, was started: the one whose
 *  死活分析 receives its captured problem. */
export let captureRecord: number | null = null;
/** The unsaved 原题面 agreed to be replaced when that capture started. */
export let captureDiscard: TsumegoProblemTag | null = null;
export let captureCurrent: (() => boolean) | undefined;

/** LizzieFrame.startCaptureTsumeGo: what would refuse 死活分析 refuses the capture before the screen
 *  is frozen (run says why), and unsaved 原题面, which the captured problem replaces, is asked about.
 *  Then the instructions window hides and the overlays open over pictures of the displays (Rust
 *  hides the main window first when 抓取前隐藏主窗口 says so, and shows it again after). */
export async function startCapture(): Promise<void> {
  const record = shownRecord();
  const current = currentToolConfirmation();
  const go = await checkReplace(record, "capture");
  if (!go || current?.() === false) return;
  captureRecord = record;
  captureDiscard = go.discard;
  captureCurrent = current;
  closeCaptureFrame();
  if (document.documentElement.dataset.os === "mac" && !macHintShown) {
    macHintShown = true;
    messageNoModal(product("tsumegoCaptureMacPermission"));
  }
  try {
    await invoke("start_tsumego_capture");
  } catch (e) {
    await message(t("Message.title"), `${product("tsumegoCaptureStartFailed")}\n${errorText(e)}`);
  }
}
