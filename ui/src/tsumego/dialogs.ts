// 抓取死活题's instructions (CaptureTsumeGoFrame.java) and its 参数设置 (CaptureTsumeGoSettings.java),
// and LizzieFrame.startCaptureTsumeGo. Rust owns the saved settings and reads the captured problem,
// which goes into 死活分析's 编题态 (commands.ts); these windows hold only their drafts.
import { invoke } from "@tauri-apps/api/core";
import { run, shownRecord, state } from "../app";
import { errorText } from "../errorText";
import type { CaptureSettings } from "../contract/generated";
import { closeBox, formPanel, message } from "../dialogs";
import { parseJavaInt } from "../display/dialogs";
import { button, footer, primaryButton, row } from "../engine/controls";
import { plainJava } from "../engine/tuningText";
import { product, registerProduct, t } from "../i18n";
import { messageNoModal } from "../match/dialogs";
import { confirmDiscardProblem } from "./confirm";
import "./tsumego.css";

// The macOS hint names the path in each language's own System Settings (macOS 15 and later).
registerProduct({
  ZhCn: {
    tsumegoCaptureStartFailed: "未能开始抓取死活题。",
    tsumegoCaptureMacPermission: "抓取死活题需要录屏权限。\n请在 系统设置 → 隐私与安全 → 录屏与系统录音 中允许本应用。",
  },
  ZhTw: {
    tsumegoCaptureStartFailed: "未能開始抓取死活題。",
    tsumegoCaptureMacPermission: "抓取死活題需要螢幕錄影權限。\n請在 系統設定 → 隱私權與安全性 → 螢幕與系統錄音 中允許本應用程式。",
  },
  EnUs: {
    tsumegoCaptureStartFailed: "Could not start capturing a tsumego.",
    tsumegoCaptureMacPermission: "Capturing a tsumego needs permission to record the screen.\nAllow this app in System Settings → Privacy & Security → Screen & System Audio Recording.",
  },
  JaJp: {
    tsumegoCaptureStartFailed: "詰碁のキャプチャーを開始できませんでした。",
    tsumegoCaptureMacPermission: "詰碁をキャプチャーするには画面収録の許可が必要です。\nシステム設定 → プライバシーとセキュリティ → 画面収録とシステムオーディオ録音 で、このアプリを許可してください。",
  },
  KoKr: {
    tsumegoCaptureStartFailed: "사활 화면 캡처를 시작하지 못했습니다.",
    tsumegoCaptureMacPermission: "사활 화면 캡처에는 화면 기록 권한이 필요합니다.\n시스템 설정 → 개인정보 보호 및 보안 → 화면 및 시스템 오디오 녹음에서 이 앱을 허용하세요.",
  },
  ThTh: {
    tsumegoCaptureStartFailed: "เริ่มจับสึเมโกะไม่ได้",
    tsumegoCaptureMacPermission: "การจับภาพสึเมโกะต้องได้รับสิทธิ์บันทึกหน้าจอ\nอนุญาตแอปนี้ได้ที่ การตั้งค่าระบบ → ความเป็นส่วนตัวและความปลอดภัย → การบันทึกหน้าจอและเสียงระบบ",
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

function closeCaptureFrame(): void {
  captureWindow?.remove();
  captureWindow = null;
}

/** LizzieFrame.openCaptureTsumego: the instructions window at (20, 20), always above the
 *  workbench; an open one is replaced. */
export function openCaptureFrame(): void {
  closeCaptureFrame();
  const { box, body } = windowBox(t("CaptureTsumeGoFrame.title"), "capture-frame", closeCaptureFrame);
  box.dataset.key = "capture.frame";
  box.tabIndex = -1;
  const grid = el("div", "capture-grid");
  const steps = [t("CaptureTsumeGoFrame.lblStep1"), t("CaptureTsumeGoFrame.lblStep2"), t("CaptureTsumeGoFrame.lblStep3")];
  steps.forEach((step, i) => {
    // Swing HTML labels: their line breaks and spaces as text.
    const text = el("div", "capture-step", plainJava(step));
    const picture = el("img");
    picture.src = `/assets/capture${i + 1}.png`;
    picture.alt = "";
    grid.append(text, picture);
  });
  const settings = button(t("CaptureTsumeGoFrame.btnSettings"), () => void openCaptureSettings());
  settings.dataset.key = "capture.settings";
  const start = primaryButton(t("CaptureTsumeGoFrame.btnStart"), () => void startCapture());
  start.dataset.key = "capture.start";
  body.append(grid);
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

/** 参数设置 over the instructions window: five IntDocument fields as one group of rows; 确定 saves
 *  them all only when each parses (else Menu.inputIntegerHint) and closes either way. */
async function openCaptureSettings(): Promise<void> {
  const saved = state.view?.settings.tsumego.capture;
  if (!saved) return;
  const body = el("div", "capture-settings");
  const fields = {
    blackOffset: intField(saved.blackOffset, "capture.blackOffset"),
    whiteOffset: intField(saved.whiteOffset, "capture.whiteOffset"),
    blackPercent: intField(saved.blackPercent, "capture.blackPercent"),
    whitePercent: intField(saved.whitePercent, "capture.whitePercent"),
    grayOffset: intField(saved.grayOffset, "capture.grayOffset"),
  };
  row(body, named(t("CaptureTsumeGoSettings.lblBlackOffset")), "", fields.blackOffset);
  row(body, named(t("CaptureTsumeGoSettings.lblWhiteOffset")), "", fields.whiteOffset);
  row(body, named(t("CaptureTsumeGoSettings.lblBlackPercent")), "", fields.blackPercent);
  row(body, named(t("CaptureTsumeGoSettings.lblWhitePercent")), "", fields.whitePercent);
  row(body, named(t("CaptureTsumeGoSettings.lblGrayOffset")), "", fields.grayOffset);
  const dialog = formPanel(t("CaptureTsumeGoSettings.title"), body);
  const confirm = primaryButton(t("CaptureTsumeGoSettings.btnConfirm"), async () => {
    const values = Object.fromEntries(Object.entries(fields).map(([k, f]) => [k, parseJavaInt(f.value)]));
    if (Object.values(values).some((v) => v === null)) await message(t("Message.title"), t("Menu.inputIntegerHint"));
    else void run({ type: "SetCaptureSettings", settings: values as CaptureSettings });
    await dialog.close();
  });
  confirm.dataset.key = "capture.settingsConfirm";
  const cancel = button(t("CaptureTsumeGoSettings.btnCancel"), () => void dialog.close());
  cancel.dataset.key = "capture.settingsCancel";
  footer(body, { primary: confirm, cancel });
  await dialog.closed;
}

let macHintShown = false;

/** The record shown when the capture running now, or the last one, was started: the one whose
 *  死活分析 receives its captured problem. */
export let captureRecord: number | null = null;

/** LizzieFrame.startCaptureTsumeGo: the instructions window hides and the full-screen overlay opens
 *  over a picture of the screen (Rust minimizes the main window first and restores it after). The
 *  captured problem replaces a running session's 原题面, so unsaved 原题面 is asked about first. */
export async function startCapture(): Promise<void> {
  if (state.view?.tsumego?.problem_dirty && !(await confirmDiscardProblem("capture"))) return;
  captureRecord = shownRecord();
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
