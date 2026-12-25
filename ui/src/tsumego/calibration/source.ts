// When a problem picture may be pasted and what may stop it, without the DOM or Tauri: Ctrl+V /
// Cmd+V in 改题, the words for a picture the core refused, and 抓取死活题 参数设置's ranges and
// defaults (the core's CaptureSettings).
import { CAPTURE_SETTING_RANGES } from "../../contract/generated.ts";
import type { CaptureSettings, ImageRejection, TsumegoSessionView } from "../../contract/generated.ts";

/** Whether Ctrl+V / Cmd+V reads a problem picture: in 改题. */
export function pastesPictures(session: TsumegoSessionView | null | undefined): boolean {
  return session?.mode === "Frame" && session.phase === "Editing";
}

/** A product message: its key and arguments. */
export interface PictureMessage {
  key: string;
  args: (string | number)[];
}

/** Why the core did not take a picture, in the user's terms. */
export function rejectionMessage(reason: ImageRejection): PictureMessage {
  switch (reason.kind) {
    case "Empty":
      return { key: "tsumegoPictureEmpty", args: [] };
    case "Unsupported":
      return { key: "tsumegoPictureUnsupported", args: [] };
    case "TooLarge":
      return { key: "tsumegoPictureTooLarge", args: [reason.max_mib] };
    case "TooManyPixels":
      return { key: "tsumegoPictureTooManyPixels", args: [reason.width, reason.height, reason.max_side, reason.max_megapixels] };
    case "Corrupt":
      return { key: "tsumegoPictureCorrupt", args: [] };
  }
}

export type CaptureField = keyof CaptureSettings;

/** The dialog's order: black, white, then what tells them apart. */
const DIALOG_ORDER: readonly CaptureField[] = ["blackOffset", "whiteOffset", "blackPercent", "whitePercent", "grayOffset", "sensitivity"];

/** 抓取死活题 参数设置 as the core keeps them: each value's range and default, in the dialog's order. */
export const CAPTURE_FIELDS = DIALOG_ORDER.map((field) => CAPTURE_SETTING_RANGES.find((r) => r.field === field)!);

export const CAPTURE_DEFAULTS = Object.fromEntries(CAPTURE_FIELDS.map((f) => [f.field, f.default])) as CaptureSettings;

/** The typed values when each is a whole number in its range; else the first field that is not,
 *  with its range. `parse` reads a typed integer (null when it is none). */
export function checkCaptureSettings(
  typed: Record<CaptureField, string>,
  parse: (text: string) => number | null,
): { ok: true; settings: CaptureSettings } | { ok: false; field: CaptureField; min: number; max: number } {
  const settings = {} as CaptureSettings;
  for (const { field, min, max } of CAPTURE_FIELDS) {
    const value = parse(typed[field]);
    if (value === null || value < min || value > max) return { ok: false, field, min, max };
    settings[field] = value;
  }
  return { ok: true, settings };
}
