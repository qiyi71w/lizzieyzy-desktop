// 打开图片 and 粘贴图片识图: a problem picture from a file or the clipboard is checked and held by
// the core (src-tauri tsumego_image.rs), its grid calibrated on the calibration layer, and the
// stones read there become 死活分析's problem like a screen capture's, played on at once: outside a
// session in a new one on the record shown, inside one in place of 原题面 (the record it will
// restore is kept). What would refuse 死活分析 refuses the picture before anything is read.
// One picture comes in at a time: the core holds one.
import { invoke } from "@tauri-apps/api/core";
import { pasteRecord, run, shownRecord, state } from "../app";
import type { CalibrationGrid, CaptureSettings, CapturedProblem, PictureLoad } from "../contract/generated";
import { message } from "../dialogs";
import { errorText } from "../errorText";
import { product, t } from "../i18n";
import { messageNoModal } from "../match/dialogs";
import { calibrate, rgbaPicture, type PictureSource } from "./calibration/view";
import { pastesPictures, rejectionMessage } from "./calibration/source";
import { currentToolConfirmation } from "./floating";
import { confirmPlacement } from "./placement";
import "./calibration/text";

/** The held picture, as the calibration layer reads it. */
const heldPicture: PictureSource = {
  picture: async () => rgbaPicture(await invoke<ArrayBuffer>("tsumego_image_picture")),
  preview: (grid: CalibrationGrid, settings: CaptureSettings) => invoke<number[] | null>("tsumego_image_preview", { grid, settings }),
  problem: (grid: CalibrationGrid, settings: CaptureSettings) =>
    invoke<CapturedProblem>("tsumego_image_problem", { grid, settings }),
};

/** Whether a captured or pictured problem may come in now: what refuses 死活分析 says why (run shows
 *  it). */
export async function importAllowed(record: number | null): Promise<boolean> {
  const r = await run({ type: "Tsumego", op: { op: "CheckImport" } }, record);
  return r?.type === "Done";
}

/** Enters a captured or calibrated problem. */
export async function enterProblem(problem: CapturedProblem, record: number | null, current?: () => boolean): Promise<void> {
  const valid = () => shownRecord() === record && current?.() !== false;
  if (!valid()) return;
  const placed = problem.x === null || problem.y === null ? await confirmPlacement(problem) : problem;
  if (placed && valid()) await run({ type: "Tsumego", op: { op: "EnterCaptured", problem: placed } }, record);
}

let importing = false;

/** Runs one import: another asked for while one is read or calibrated is ignored. */
async function oneAtATime(flow: () => Promise<void>): Promise<void> {
  if (importing) return;
  importing = true;
  try {
    await flow();
  } finally {
    importing = false;
  }
}

/** A picture the core loaded (or refused) is calibrated and its problem entered. */
async function calibrateLoaded(loaded: PictureLoad, record: number | null, toolCurrent?: () => boolean): Promise<void> {
  // CheckImport tests availability, not ownership. The same tool can now show another problem.
  const current = () => shownRecord() === record && toolCurrent?.() !== false;
  try {
    if (loaded.type === "Cancelled" || !current()) return;
    if (loaded.type === "Rejected") {
      const why = rejectionMessage(loaded.reason);
      await message(t("Message.title"), product(why.key, ...why.args), "warning");
      return;
    }
    const allowed = await importAllowed(record);
    const saved = state.view?.settings.tsumego.capture;
    if (!allowed || !saved || !current()) return;
    let result;
    try {
      result = await calibrate(heldPicture, loaded.detected, saved, { notify: messageNoModal });
    } catch (e) {
      // The held picture could not be shown: said, and the problem stays as it was.
      await failed(e);
      return;
    }
    if (!result || !current()) return;
    // 灵敏度 tuned on the picture is kept for the next one.
    if (result.sensitivity !== saved.sensitivity) void run({ type: "SetCaptureSensitivity", sensitivity: result.sensitivity });
    await enterProblem(result.problem, record, current);
  } finally {
    await invoke("tsumego_image_close");
  }
}

async function failed(e: unknown): Promise<void> {
  console.error("problem picture", e);
  await message(t("Message.title"), `${product("tsumegoPictureFailed")}\n${errorText(e)}`, "warning");
}

/** 打开图片: the system chooser, then the calibration. */
export function openProblemPicture(): Promise<void> {
  const current = currentToolConfirmation();
  return oneAtATime(async () => {
    const record = shownRecord();
    if (!(await importAllowed(record))) return;
    let loaded: PictureLoad;
    try {
      loaded = await invoke<PictureLoad>("tsumego_image_open");
    } catch (e) {
      await failed(e);
      return;
    }
    await calibrateLoaded(loaded, record, current);
  });
}

/** What the clipboard gave: src-tauri tsumego_image.rs `Pasted`. */
type Pasted = { type: "Picture"; load: PictureLoad } | { type: "Text" | "Empty" | "Unreadable" };

/** The clipboard's picture is calibrated; `text` takes over, for the same `record`, when it holds
 *  text. Without either a note says so without a dialog, and nothing else is done. */
async function paste(record: number | null, current: (() => boolean) | undefined, text?: (record: number | null) => void): Promise<void> {
  let pasted: Pasted;
  try {
    pasted = await invoke<Pasted>("tsumego_image_paste");
  } catch (e) {
    await failed(e);
    return;
  }
  if (pasted.type === "Picture") await calibrateLoaded(pasted.load, record, current);
  else if (current?.() === false) return;
  else if (pasted.type === "Text" && text) text(record);
  else messageNoModal(product(pasted.type === "Unreadable" ? "tsumegoClipboardUnreadable" : "tsumegoPictureNoClipboard"));
}

/** 粘贴图片识图: the clipboard's picture, calibrated. */
export function pasteProblemPicture(): Promise<void> {
  const current = currentToolConfirmation();
  return oneAtATime(async () => {
    const record = shownRecord();
    if (await importAllowed(record)) await paste(record, current);
  });
}

/** System Paste and the board shortcut: only 改题 looks for an image before trying SGF. */
export function pasteFromBoard(): Promise<void> {
  if (!pastesPictures(state.view?.tsumego)) return pasteRecord();
  const current = currentToolConfirmation();
  return oneAtATime(() => paste(shownRecord(), current, pasteRecord));
}
