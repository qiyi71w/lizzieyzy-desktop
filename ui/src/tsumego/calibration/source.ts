// Where a problem picture comes from and what may stop it, without the DOM or Tauri: the
// clipboard's content as 粘贴图片识图 and Ctrl+V / Cmd+V in 编题态 read it, the words for a picture
// the core refused, and 抓取死活题 参数设置's ranges and defaults (the core's CaptureSettings).
import { CAPTURE_SETTING_RANGES } from "../../contract/generated.ts";
import type { CaptureSettings, ImageRejection, TsumegoSessionView } from "../../contract/generated.ts";

/** The most bytes of a clipboard picture sent to the core (the core's `MAX_IMAGE_BYTES`, which
 *  refuses more on its own): a larger one is refused before it is copied. */
export const MAX_PICTURE_BYTES = 32 << 20;

/** What the clipboard holds, as far as a problem picture goes: `denied` when the window may not
 *  read it, `unreadable` when it offered a picture none of whose forms arrived. */
export type ClipboardContent =
  | { kind: "image"; picture: Blob }
  | { kind: "text" }
  | { kind: "empty" }
  | { kind: "unreadable" }
  | { kind: "denied" };

/** The clipboard's first picture (in the first form of it that arrives), else whether it holds
 *  text. */
export async function readClipboard(read: () => Promise<ClipboardItems>): Promise<ClipboardContent> {
  let items: ClipboardItems;
  try {
    items = await read();
  } catch {
    return { kind: "denied" };
  }
  let offered = false;
  for (const item of items) {
    for (const type of item.types.filter((t) => t.startsWith("image/"))) {
      offered = true;
      try {
        return { kind: "image", picture: await item.getType(type) };
      } catch {
        // This form could not be delivered: try the next.
      }
    }
  }
  if (items.some((item) => item.types.includes("text/plain"))) return { kind: "text" };
  return { kind: offered ? "unreadable" : "empty" };
}

/** What Ctrl+V / Cmd+V in 死活围墙's 编题态 does with the clipboard: calibrates its picture; pastes
 *  a game record when it holds text, or when the window may not read it (the record paste reads the
 *  clipboard itself); otherwise leaves a note. */
export function editingPaste(content: ClipboardContent): "picture" | "record" | "note" {
  switch (content.kind) {
    case "image":
      return "picture";
    case "text":
    case "denied":
      return "record";
    case "empty":
    case "unreadable":
      return "note";
  }
}

/** Whether Ctrl+V / Cmd+V reads a problem picture: in 死活围墙's 编题态. */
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

/** A clipboard picture too large to send: the core's own refusal. */
export function tooLarge(picture: Blob): ImageRejection | null {
  return picture.size > MAX_PICTURE_BYTES ? { kind: "TooLarge", max_mib: MAX_PICTURE_BYTES >> 20 } : null;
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
