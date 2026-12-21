// 打开图片 and 粘贴图片识图: a problem picture from a file or the clipboard is checked and held by
// the core (src-tauri tsumego_image.rs), its grid calibrated on the calibration layer, and the
// stones read there enter 死活分析's 编题态 like a screen capture's: outside a session as a new
// one on the record shown, inside one in place of 原题面 (the record it will restore is kept).
// What would refuse 死活分析 refuses the picture before anything is read; unsaved 原题面 is asked
// about before the calibration starts, and again on entry when it was edited after that answer.
// One picture comes in at a time: the core holds one.
import { invoke } from "@tauri-apps/api/core";
import { pasteRecord, run, shownRecord, state } from "../app";
import type { CalibrationGrid, CaptureSettings, CapturedProblem, PictureLoad, TsumegoProblemTag } from "../contract/generated";
import { message, options } from "../dialogs";
import { errorText } from "../errorText";
import { product, t } from "../i18n";
import { messageNoModal } from "../match/dialogs";
import { calibrate, rgbaPicture, type PictureSource } from "./calibration/view";
import { editingPaste, readClipboard, rejectionMessage, tooLarge, type ClipboardContent } from "./calibration/source";
import { confirmDiscardProblem } from "./confirm";
import { currentToolConfirmation } from "./floating";
import { importReadingSummary } from "./readingText";
import "./calibration/text";

/** The held picture, as the calibration layer reads it. */
const heldPicture: PictureSource = {
  picture: async () => rgbaPicture(await invoke<ArrayBuffer>("tsumego_image_picture")),
  preview: (grid: CalibrationGrid, settings: CaptureSettings) => invoke<number[] | null>("tsumego_image_preview", { grid, settings }),
  problem: (grid: CalibrationGrid, direction: number, settings: CaptureSettings) =>
    invoke<CapturedProblem>("tsumego_image_problem", { grid, direction, settings }),
};

/** Whether a picture may come in now: what refuses 死活分析 says why (run shows it). */
async function importAllowed(record: number | null): Promise<boolean> {
  const r = await run({ type: "Tsumego", op: { op: "CheckImport" } }, record);
  return r?.type === "Done" || r?.type === "TsumegoNeedsDiscardConfirmation";
}

type Replacing = "capture" | "picture";

/** Whether a captured or pictured problem may replace 原题面 now, the user asked when it has
 *  unsaved edits: null to stop (refused or kept), else what `enterProblem` is sent with, the
 *  problem agreed to drop or null when nothing unsaved goes. */
export async function checkReplace(record: number | null, kind: Replacing): Promise<{ discard: TsumegoProblemTag | null } | null> {
  const r = await run({ type: "Tsumego", op: { op: "CheckImport" } }, record);
  if (r?.type === "Done") return { discard: null };
  if (r?.type === "TsumegoNeedsDiscardConfirmation" && (await confirmDiscardProblem(kind, r.mode))) return { discard: r.problem };
  return null;
}

/** Freeze the reading decision before asking; a second discard question never renews it. */
export async function enterProblem(problem: CapturedProblem, record: number | null, discard: TsumegoProblemTag | null, kind: Replacing, current?: () => boolean): Promise<void> {
  const route = state.view?.importReading;
  if (!route || current?.() === false) return;
  const reading = problem.stones.some(stone => stone === 1 || stone === 2) ? route : { ...route, automatic: false };

  const { version } = reading;
  const remote = reading.automatic && !!reading.destination;
  const choices: [string, string][] = [[product(reading.automatic ? "importReadingRead" : "calibDone"), "tsumego.importReading.confirm"]];
  if (remote) choices.push([product("importReadingSkip"), "tsumego.importReading.skip"]);
  choices.push([product("cancel"), "tsumego.importReading.cancel"]);
  const choice = await options(product("importReadingTitle"), importReadingSummary(reading), choices, 0, remote ? "warning" : "info");
  const skip = remote && choice === 1;
  if ((choice !== 0 && !skip) || current?.() === false) return;
  const op = { op: "ImportProblem", problem, discard, version, skip } as const;
  let r = await run({ type: "Tsumego", op }, record);
  if (r?.type === "TsumegoNeedsDiscardConfirmation") {
    if (current?.() === false || !(await confirmDiscardProblem(kind, r.mode)) || current?.() === false) return;
    r = await run({ type: "Tsumego", op: { ...op, discard: r.problem } }, record);
  }
  if (r?.type === "Unchanged") await message(t("Message.title"), product("importReadingStale"), "warning");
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

/** A picture the core loaded (or refused) is calibrated and its problem entered into 编题态. */
async function calibrateLoaded(loaded: PictureLoad, record: number | null, current?: () => boolean): Promise<void> {
  try {
    if (loaded.type === "Cancelled" || current?.() === false) return;
    if (loaded.type === "Rejected") {
      const why = rejectionMessage(loaded.reason);
      await message(t("Message.title"), product(why.key, ...why.args), "warning");
      return;
    }
    const go = await checkReplace(record, "picture");
    const saved = state.view?.settings.tsumego.capture;
    if (!go || !saved || current?.() === false) return;
    let result;
    try {
      result = await calibrate(heldPicture, loaded.detected, saved, { notify: messageNoModal });
    } catch (e) {
      // The held picture could not be shown: said, and the problem stays as it was.
      await failed(e);
      return;
    }
    if (!result || current?.() === false) return;
    // 灵敏度 tuned on the picture is kept for the next one.
    if (result.sensitivity !== saved.sensitivity) void run({ type: "SetCaptureSensitivity", sensitivity: result.sensitivity });
    await enterProblem(result.problem, record, go.discard, "picture", current);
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

/** A clipboard picture into the core: refused at once when it is larger than the core takes. */
async function pastePicture(picture: Blob, record: number | null, current?: () => boolean): Promise<void> {
  const refused = tooLarge(picture);
  let loaded: PictureLoad;
  try {
    loaded = refused
      ? { type: "Rejected", reason: refused }
      : await invoke<PictureLoad>("tsumego_image_paste", new Uint8Array(await picture.arrayBuffer()));
  } catch (e) {
    await failed(e);
    return;
  }
  await calibrateLoaded(loaded, record, current);
}

const readSystemClipboard = () => readClipboard(() => navigator.clipboard.read());

/** What the clipboard offered instead of a picture, told without a dialog. */
function noPicture(kind: ClipboardContent["kind"]): void {
  const unread = kind === "unreadable" || kind === "denied";
  messageNoModal(product(unread ? "tsumegoClipboardUnreadable" : "tsumegoPictureNoClipboard"));
}

/** 粘贴图片识图: the clipboard's picture, calibrated; without one a note says what to copy, and
 *  nothing else is done. */
export function pasteProblemPicture(): Promise<void> {
  const current = currentToolConfirmation();
  return oneAtATime(async () => {
    const record = shownRecord();
    if (!(await importAllowed(record))) return;
    const content = await readSystemClipboard();
    if (content.kind === "image") await pastePicture(content.picture, record, current);
    else noPicture(content.kind);
  });
}

/** Ctrl+V / Cmd+V in 死活围墙's 编题态 (`editingPaste`): a picture is calibrated, a game record is
 *  pasted as everywhere else, or a note says there is no picture and the session stays. */
export function pasteInEditing(): Promise<void> {
  const current = currentToolConfirmation();
  return oneAtATime(async () => {
    const record = shownRecord();
    const content = await readSystemClipboard();
    const action = editingPaste(content);
    if (content.kind === "image") await pastePicture(content.picture, record, current);
    else if (action === "record") pasteRecord();
    else noPicture(content.kind);
  });
}
