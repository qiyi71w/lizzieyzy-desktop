// 死活题 (TsumeGoFrame.java), 抓取死活题's instructions (CaptureTsumeGoFrame.java) and its 参数设置
// (CaptureTsumeGoSettings.java), and LizzieFrame.startCaptureTsumeGo. Rust owns the saved choices,
// the frame and the captured problem; these windows hold only their drafts.
import { invoke } from "@tauri-apps/api/core";
import { run, shownRecord, state } from "../app";
import { OTHER_RECORD } from "../contract/client";
import { errorText } from "../errorText";
import type { CaptureSettings, TsumegoAttacker, TsumegoFrameSettings, TsumegoKoThreat, TsumegoToPlay } from "../contract/generated";
import { closeBox, formPanel, message } from "../dialogs";
import { parseJavaInt } from "../display/dialogs";
import { choosePlacement } from "../editing/commands";
import { edit } from "../editing/state";
import { button, footer, primaryButton, row, segmented } from "../engine/controls";
import { plainJava } from "../engine/tuningText";
import { product, registerProduct, t } from "../i18n";
import { messageNoModal } from "../match/dialogs";
import { classifyFrameResult, frameFailureMessage, validateWallDistance } from "./validation";
import "./tsumego.css";

// The macOS hint names the path in each language's own System Settings (macOS 15 and later).
registerProduct({
  ZhCn: {
    tsumegoCaptureStartFailed: "未能开始抓取死活题。",
    tsumegoCaptureMacPermission: "抓取死活题需要录屏权限。\n请在 系统设置 → 隐私与安全 → 录屏与系统录音 中允许本应用。",
    tsumegoEmptyBoard: "当前棋盘为空，无法构建死活围墙。请先摆入题目棋子。",
    tsumegoAllEdgesTouched: "棋子已接近棋盘四边，当前墙面间距下无法构建死活围墙。请减小墙面间距或调整棋形位置。",
    tsumegoWallDistanceRange: "墙面间距须为 {0} 到 {1} 之间的整数。",
    tsumegoBoardTooSmall: "当前棋盘尺寸过小，无法构建死活围墙。",
  },
  ZhTw: {
    tsumegoCaptureStartFailed: "未能開始抓取死活題。",
    tsumegoCaptureMacPermission: "抓取死活題需要螢幕錄影權限。\n請在 系統設定 → 隱私權與安全性 → 螢幕與系統錄音 中允許本應用程式。",
    tsumegoEmptyBoard: "目前棋盤為空，無法建構死活圍牆。請先擺入題目棋子。",
    tsumegoAllEdgesTouched: "棋子已接近棋盤四邊，目前牆面間距下無法建構死活圍牆。請減小牆面間距或調整棋形位置。",
    tsumegoWallDistanceRange: "牆面間距須為 {0} 到 {1} 之間的整數。",
    tsumegoBoardTooSmall: "目前棋盤尺寸過小，無法建構死活圍牆。",
  },
  EnUs: {
    tsumegoCaptureStartFailed: "Could not start capturing a tsumego.",
    tsumegoCaptureMacPermission: "Capturing a tsumego needs permission to record the screen.\nAllow this app in System Settings → Privacy & Security → Screen & System Audio Recording.",
    tsumegoEmptyBoard: "The board is empty. Place the problem stones before building a tsumego frame.",
    tsumegoAllEdgesTouched: "Stones reach all four edges at this wall distance, leaving no room for a tsumego frame. Use a smaller wall distance or adjust the position.",
    tsumegoWallDistanceRange: "Wall distance must be a whole number from {0} to {1}.",
    tsumegoBoardTooSmall: "This board is too small to build a tsumego frame.",
  },
  JaJp: {
    tsumegoCaptureStartFailed: "詰碁のキャプチャーを開始できませんでした。",
    tsumegoCaptureMacPermission: "詰碁をキャプチャーするには画面収録の許可が必要です。\nシステム設定 → プライバシーとセキュリティ → 画面収録とシステムオーディオ録音 で、このアプリを許可してください。",
    tsumegoEmptyBoard: "碁盤が空のため詰碁の囲いを作成できません。先に問題の石を配置してください。",
    tsumegoAllEdgesTouched: "石が四辺に近く、現在の壁の間隔では詰碁の囲いを作成できません。壁の間隔を小さくするか、配置を調整してください。",
    tsumegoWallDistanceRange: "壁の間隔は {0} から {1} までの整数で入力してください。",
    tsumegoBoardTooSmall: "現在の碁盤サイズでは小さすぎるため、詰碁の囲いを作成できません。",
  },
  KoKr: {
    tsumegoCaptureStartFailed: "사활 화면 캡처를 시작하지 못했습니다.",
    tsumegoCaptureMacPermission: "사활 화면 캡처에는 화면 기록 권한이 필요합니다.\n시스템 설정 → 개인정보 보호 및 보안 → 화면 및 시스템 오디오 녹음에서 이 앱을 허용하세요.",
    tsumegoEmptyBoard: "바둑판이 비어 있어 사활 울타리를 만들 수 없습니다. 먼저 문제의 돌을 배치하세요.",
    tsumegoAllEdgesTouched: "돌이 네 변에 모두 가까워 현재 벽 간격으로는 사활 울타리를 만들 수 없습니다. 벽 간격을 줄이거나 배치를 조정하세요.",
    tsumegoWallDistanceRange: "벽 간격은 {0}에서 {1} 사이의 정수여야 합니다.",
    tsumegoBoardTooSmall: "현재 바둑판 크기가 너무 작아 사활 울타리를 만들 수 없습니다.",
  },
  ThTh: {
    tsumegoCaptureStartFailed: "เริ่มจับสึเมโกะไม่ได้",
    tsumegoCaptureMacPermission: "การจับภาพสึเมโกะต้องได้รับสิทธิ์บันทึกหน้าจอ\nอนุญาตแอปนี้ได้ที่ การตั้งค่าระบบ → ความเป็นส่วนตัวและความปลอดภัย → การบันทึกหน้าจอและเสียงระบบ",
    tsumegoEmptyBoard: "กระดานว่างอยู่ จึงสร้างกรอบสึเมโกะไม่ได้ โปรดวางหมากของโจทย์ก่อน",
    tsumegoAllEdgesTouched: "หมากอยู่ชิดทั้งสี่ด้านของกระดาน จึงสร้างกรอบสึเมโกะด้วยระยะห่างกำแพงนี้ไม่ได้ โปรดลดระยะห่างกำแพงหรือปรับตำแหน่งหมาก",
    tsumegoWallDistanceRange: "ระยะห่างกำแพงต้องเป็นจำนวนเต็มตั้งแต่ {0} ถึง {1}",
    tsumegoBoardTooSmall: "ขนาดกระดานนี้เล็กเกินกว่าจะสร้างกรอบสึเมโกะได้",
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

/** A Swing button that is not focusable (setFocusable(false)): a press keeps the focus where it is. */
function unfocusable(b: HTMLButtonElement): HTMLButtonElement {
  b.tabIndex = -1;
  b.addEventListener("mousedown", (e) => e.preventDefault());
  return b;
}

/** A window of its own (JDialog / JFrame) inside the workbench: non-modal, above the workbench and
 *  below modal dialogs, the dialog frame with the close box in its title; Escape in the window is
 *  the close box. `body` follows the title and scrolls under it; its footer is the window's button
 *  row. */
function windowBox(title: string, cls: string, close: () => void): { box: HTMLDivElement; body: HTMLDivElement } {
  const box = el("div", `modal-box engine-dialog tsumego-window ${cls}`);
  box.setAttribute("role", "dialog");
  box.setAttribute("aria-label", title);
  // Usable while WaitForAnalysis disables the main window, like the Java window.
  box.dataset.freeWindow = "";
  const head = el("div", "modal-title tsumego-title", title);
  const x = unfocusable(closeBox(close));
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

// ------------------------------------------------------------------ 死活题

let tsumegoWindow: HTMLElement | null = null;

function closeTsumego(): void {
  tsumegoWindow?.remove();
  tsumegoWindow = null;
}

/** A ButtonGroup of non-focusable radio buttons as one segmented control; `name` prefixes each
 *  choice's automation key, which its segment carries. */
function radios<T extends string>(name: string, value: T, choices: [T, string][]): { el: HTMLElement; get: () => T } {
  const seg = segmented(name, choices, value);
  seg.inputs.forEach((radio, k) => {
    radio.tabIndex = -1;
    radio.parentElement!.dataset.key = `${name}.${choices[k][0]}`;
  });
  return { el: seg.el, get: seg.value };
}

/** LizzieFrame.openTsumego: an open 死活题 window is replaced by a new one with the saved choices.
 *  确定 frames the record shown when the window opened; with another record open by then it does
 *  nothing. */
export function openTsumego(): void {
  closeTsumego();
  const saved = state.view?.settings.tsumego.frame;
  if (!saved) return;
  const record = shownRecord();
  const openedSize = state.view?.document.size ?? { width: 19, height: 19 };
  const { box, body } = windowBox(t("TsumeGoFrame.title"), "tsumego-frame", closeTsumego);
  box.dataset.name = "tsumego.frame";
  // 先手方, 进攻方, 添加劫材 and 墙面间距 as one group of rows.
  const toPlay = radios<TsumegoToPlay>("tsumego.toPlay", saved.toPlay, [
    ["Keep", t("TsumeGoFrame.rdoKeepOn")],
    ["Black", t("TsumeGoFrame.rdoBlackToPlay")],
    ["White", t("TsumeGoFrame.rdoWhiteToPlay")],
  ]);
  const attacker = radios<TsumegoAttacker>("tsumego.attacker", saved.attacker, [
    ["Auto", t("TsumeGoFrame.rdoAutoDetect")],
    ["Black", t("TsumeGoFrame.rdoBlackAttack")],
    ["White", t("TsumeGoFrame.rdoWhiteAttack")],
  ]);
  const koThreat = radios<TsumegoKoThreat>("tsumego.ko", saved.koThreat, [
    ["Both", t("TsumeGoFrame.rdoKoBoth")],
    ["Attacker", t("TsumeGoFrame.rdoKoAttacker")],
    ["Defender", t("TsumeGoFrame.rdoKoDefender")],
    ["None", t("TsumeGoFrame.rdoKoNone")],
  ]);
  const wall = el("input");
  wall.type = "text";
  wall.inputMode = "numeric";
  wall.value = String(saved.wallDistance);
  wall.dataset.key = "tsumego.wall";
  row(body, t("TsumeGoFrame.lblToPlay"), "", toPlay.el);
  row(body, t("TsumeGoFrame.lblAttacker"), "", attacker.el);
  row(body, t("TsumeGoFrame.lblKoThreat"), "", koThreat.el);
  row(body, t("TsumeGoFrame.lblWallDistance"), "", wall);

  const capture = unfocusable(button(t("TsumeGoFrame.btnCapture"), () => {
    openCaptureFrame();
    closeTsumego();
  }));
  capture.dataset.key = "tsumego.capture";
  const confirm = primaryButton(t("TsumeGoFrame.btnConfirm"), async () => {
    const boardSize = state.view?.document.id === record ? state.view.document.size : openedSize;
    const checked = validateWallDistance(wall.value, boardSize);
    if (!checked.ok) {
      const msg = frameFailureMessage(checked.failure);
      await message(t("Message.title"), product(msg.key, ...msg.args));
      wall.focus();
      wall.select();
      return;
    }
    const settings: TsumegoFrameSettings = {
      toPlay: toPlay.get(),
      attacker: attacker.get(),
      koThreat: koThreat.get(),
      wallDistance: checked.value,
      allowBoxOnly: saved.allowBoxOnly,
    };
    closeTsumego();
    void frame(settings, record);
  });
  confirm.dataset.key = "tsumego.confirm";
  const cancel = button(t("TsumeGoFrame.btnCancel"), closeTsumego);
  cancel.dataset.key = "tsumego.cancel";
  // 屏幕抓取 ends this window by opening 抓取死活题.
  footer(body, { primary: confirm, others: [capture], cancel });

  // The window takes its own keys, like a focused Swing dialog; Shift+T starts the capture.
  box.addEventListener("keydown", (e) => {
    e.stopPropagation();
    if (e.code === "KeyT" && e.shiftKey && e.target !== wall) {
      e.preventDefault();
      closeTsumego();
      void startCapture();
    }
  });
  document.body.append(box);
  tsumegoWindow = box;
  confirm.focus();
}

/** 确定: build the frame, end insert mode when framed, and surface structured feedback for
 *  empty boards, all-edges-touched positions, invalid wall distances, and missing ko-threat room.
 *  With another record open by then nothing was framed and that record stays untouched. */
async function frame(settings: TsumegoFrameSettings, record: number | null): Promise<void> {
  const result = await edit({ op: "FrameTsumego", settings }, record);
  if (!result || result.type === "Refused" || result === OTHER_RECORD) return;
  const feedback = classifyFrameResult(result);
  if (feedback.kind === "notFramed") {
    await message(t("Message.title"), product(feedback.key, ...feedback.args));
    return;
  }
  if (feedback.kind !== "framed") return;
  choosePlacement("alternate", false);
  for (const color of feedback.noRoom) {
    const side = color === "Black" ? t("Tsumego.noRoomForKoThreat.black") : t("Tsumego.noRoomForKoThreat.white");
    await message(t("Message.title"), `${t("Tsumego.noRoomForKoThreat1")} [${side}] ${t("Tsumego.noRoomForKoThreat2")}`);
  }
}

// ------------------------------------------------------------------ 抓取死活题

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
  const settings = unfocusable(button(t("CaptureTsumeGoFrame.btnSettings"), () => void openCaptureSettings()));
  settings.dataset.key = "capture.settings";
  const start = unfocusable(primaryButton(t("CaptureTsumeGoFrame.btnStart"), () => void startCapture()));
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

/** The record shown when the capture running now, or the last one, was started: the one its
 *  captured problem is loaded into. */
export let captureRecord: number | null = null;

/** LizzieFrame.startCaptureTsumeGo: the instructions window hides and the full-screen overlay opens
 *  over a picture of the screen (Rust minimizes the main window first and restores it after). */
export async function startCapture(): Promise<void> {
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
