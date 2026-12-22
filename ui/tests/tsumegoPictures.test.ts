// A problem picture's way in (ui/src/tsumego/calibration): the calibration of its grid (the grid
// found in it, the three points, right click back a step, the corners dragged), where a screen
// capture's picture and the floating bar lie on its overlay, what Ctrl+V / Cmd+V and 粘贴图片识图
// read from the clipboard (fixtures here, not the system clipboard), the words for a refused
// picture, 抓取死活题 参数设置's ranges and defaults, and the words in every language (抓取前隐藏主窗口
// among them). Run with `npm test`.
import assert from "node:assert/strict";
import { test } from "node:test";
import type { CalibrationGrid, TsumegoSessionView } from "../src/contract/generated.ts";
import { productIn, tIn } from "../src/i18n/index.ts";
import productStrings from "../src/i18n/productStrings.json" with { type: "json" };
import {
  backCalibration,
  clickCalibration,
  cornerAt,
  dockEdge,
  dragCorner,
  gridCorners,
  screenFit,
  startCalibration,
  stepGuide,
  type Box,
  type CalibrationState,
  type Pixel,
} from "../src/tsumego/calibration/model.ts";
import {
  CAPTURE_DEFAULTS,
  CAPTURE_FIELDS,
  checkCaptureSettings,
  MAX_PICTURE_BYTES,
  editingPaste,
  pastesPictures,
  readClipboard,
  rejectionMessage,
  tooLarge,
  type CaptureField,
} from "../src/tsumego/calibration/source.ts";
import "../src/tsumego/calibration/text.ts";

const LANGUAGES = ["ZhCn", "ZhTw", "EnUs", "JaJp", "KoKr", "ThTh"] as const;

function clicks(...points: Pixel[]): CalibrationState {
  return points.reduce(clickCalibration, startCalibration(null));
}

test("a grid found in the picture is adjusted at once; without one the three points are marked", () => {
  const grid: CalibrationGrid = { left: 10, top: 20, cell_width: 30, cell_height: 30, columns: 9, rows: 7 };
  const found = startCalibration({ grid, direction: 2 });
  assert.equal(found.step, "adjust");
  assert.deepEqual(found.grid, grid);
  assert.equal(found.direction, 2);
  assert.equal(stepGuide(found), "calibAdjustFound");
  assert.equal(startCalibration(null).step, "corner");
});

test("three points give the grid: corner, the diagonal neighbour, then whole squares to the far corner", () => {
  // Squares of 20 × 24 from (100, 50), towards the lower right: the problem in the upper left.
  const s = clicks([100, 50], [120, 74], [183, 148]);
  assert.equal(s.step, "adjust");
  assert.equal(s.direction, 1);
  assert.equal(s.detected, false);
  assert.equal(stepGuide(s), "calibAdjust");
  const g = s.grid!;
  assert.deepEqual([g.left, g.top, g.columns, g.rows], [100, 50, 5, 5]);
  assert.ok(Math.abs(g.cell_width - 20.75) < 1e-9 && Math.abs(g.cell_height - 24.5) < 1e-9);

  // Towards the upper left from the corner point: the problem sits in the lower right.
  const up = clicks([300, 300], [280, 280], [200, 200]);
  assert.equal(up.direction, 4);
  assert.deepEqual([up.grid!.left, up.grid!.top, up.grid!.columns, up.grid!.rows], [200, 200, 6, 6]);
  assert.equal(clicks([300, 300], [320, 280]).direction, 3);
  assert.equal(clicks([300, 300], [280, 320]).direction, 2);
});

test("a click that marks nothing changes nothing", () => {
  // The second point on the corner's own line, and a far corner less than half a square away.
  const corner = clicks([100, 50]);
  assert.deepEqual(clickCalibration(corner, [100, 90]), corner);
  const extent = clicks([100, 50], [120, 70]);
  assert.deepEqual(clickCalibration(extent, [105, 55]), extent);
  // More lines than the largest board.
  assert.deepEqual(clickCalibration(clicks([0, 0], [2, 2]), [200, 20]), clicks([0, 0], [2, 2]));
});

test("a right click goes back one step; a found grid goes back to marking by hand", () => {
  const marked = clicks([100, 50], [120, 70], [180, 130]);
  const extent = backCalibration(marked);
  assert.equal(extent.step, "extent");
  assert.equal(extent.grid, null);
  assert.deepEqual(extent.origin, [100, 50]);
  const diagonal = backCalibration(extent);
  assert.equal(diagonal.step, "diagonal");
  assert.equal(diagonal.spacing, null);
  const corner = backCalibration(diagonal);
  assert.equal(corner.step, "corner");
  assert.equal(corner.origin, null);
  assert.deepEqual(backCalibration(corner), corner);
  const found = startCalibration({ grid: { left: 0, top: 0, cell_width: 10, cell_height: 10, columns: 5, rows: 5 }, direction: 1 });
  assert.equal(backCalibration(found).step, "corner");
});

test("dragging a corner keeps the opposite one: a square's drag adds a line, a short one lines the grid up", () => {
  const grid: CalibrationGrid = { left: 100, top: 100, cell_width: 20, cell_height: 20, columns: 5, rows: 5 };
  assert.equal(cornerAt(grid, [182, 177], 6), 3);
  assert.equal(cornerAt(grid, [150, 150], 6), null);
  // The lower right corner one square further right, 4 px further down.
  const wider = dragCorner(grid, 3, [200, 184]);
  assert.deepEqual([wider.left, wider.top, wider.columns, wider.rows], [100, 100, 6, 5]);
  assert.ok(Math.abs(wider.cell_height - 21) < 1e-9);
  // The upper left corner dragged in by a square: the lower right corner stays.
  const smaller = dragCorner(grid, 0, [121, 119]);
  const [kept, was] = [gridCorners(smaller)[3], gridCorners(grid)[3]];
  assert.ok(Math.abs(kept[0] - was[0]) < 1e-9 && Math.abs(kept[1] - was[1]) < 1e-9);
  assert.deepEqual([smaller.columns, smaller.rows], [4, 4]);
  // Never fewer than two lines, never more than the largest board.
  assert.deepEqual([dragCorner(grid, 3, [100, 100]).columns, dragCorner(grid, 3, [100, 100]).rows], [2, 2]);
  assert.equal(dragCorner(grid, 3, [100 + 20 * 80, 180]).columns, 52);
});

/** A clipboard holding items of these types; `broken` types cannot be delivered. */
function clipboard(items: string[][], broken: string[] = []): () => Promise<ClipboardItems> {
  return async () =>
    items.map((types) => ({
      types,
      getType: async (type: string) => {
        if (broken.includes(type)) throw new Error("not delivered");
        return new Blob(["x"], { type });
      },
    })) as unknown as ClipboardItems;
}

test("Ctrl+V / Cmd+V and 粘贴图片识图 read a picture first, else text, from the clipboard (fixture, not the system clipboard)", async () => {
  const picture = await readClipboard(clipboard([["text/plain"], ["text/html", "image/png"]]));
  assert.equal(picture.kind, "image");
  assert.equal(picture.kind === "image" && picture.picture.type, "image/png");
  assert.deepEqual(await readClipboard(clipboard([["text/plain"]])), { kind: "text" });
  assert.deepEqual(await readClipboard(clipboard([])), { kind: "empty" });
  assert.deepEqual(await readClipboard(clipboard([["image/png", "text/plain"]], ["image/png"])), { kind: "text" });
  // A picture offered in a form that cannot be delivered is taken in another it offers.
  const second = await readClipboard(clipboard([["image/bmp", "image/png"]], ["image/bmp"]));
  assert.equal(second.kind === "image" && second.picture.type, "image/png");
  // A picture none of whose forms arrive is unreadable; a clipboard the window may not read at all
  // is denied (its text may still be there for the record paste, which reads the clipboard itself).
  assert.deepEqual(await readClipboard(clipboard([["image/png"]], ["image/png"])), { kind: "unreadable" });
  assert.deepEqual(await readClipboard(() => Promise.reject(new Error("denied"))), { kind: "denied" });
});

test("Ctrl+V / Cmd+V in 编题态: a picture is calibrated; text, or a clipboard the window may not read, goes to the record paste; nothing there or an undelivered picture leaves a note", () => {
  assert.equal(editingPaste({ kind: "image", picture: new Blob() }), "picture");
  assert.equal(editingPaste({ kind: "text" }), "record");
  assert.equal(editingPaste({ kind: "denied" }), "record");
  assert.equal(editingPaste({ kind: "empty" }), "note");
  assert.equal(editingPaste({ kind: "unreadable" }), "note");
});

test("Ctrl+V / Cmd+V reads pictures only in 死活围墙's 编题态", () => {
  const view = (mode: TsumegoSessionView["mode"], phase: TsumegoSessionView["phase"]) => ({ mode, phase }) as TsumegoSessionView;
  assert.equal(pastesPictures(view("Frame", "Editing")), true);
  assert.equal(pastesPictures(view("Frame", "Analyzing")), false);
  assert.equal(pastesPictures(view("LocalStudy", "Analyzing")), false);
  assert.equal(pastesPictures(null), false);
});

test("a refused picture says why with the limits, and a clipboard picture over the limit is refused before it is sent", () => {
  assert.deepEqual(rejectionMessage({ kind: "TooLarge", max_mib: 32 }), { key: "tsumegoPictureTooLarge", args: [32] });
  assert.deepEqual(rejectionMessage({ kind: "TooManyPixels", width: 20000, height: 900, max_side: 12000, max_megapixels: 25 }), {
    key: "tsumegoPictureTooManyPixels",
    args: [20000, 900, 12000, 25],
  });
  const big = { size: MAX_PICTURE_BYTES + 1 } as Blob;
  assert.deepEqual(tooLarge(big), { kind: "TooLarge", max_mib: 32 });
  assert.equal(tooLarge({ size: MAX_PICTURE_BYTES } as Blob), null);
  assert.equal(productIn("EnUs", "tsumegoPictureTooLarge", 32), "The picture is larger than 32 MB and can't be opened. Shrink or crop it first.");
});

test("抓取死活题 参数设置 takes whole numbers in each range, names the first that is not, and restores the defaults", () => {
  const typed = Object.fromEntries(CAPTURE_FIELDS.map((f) => [f.field, String(CAPTURE_DEFAULTS[f.field])])) as Record<CaptureField, string>;
  const parse = (text: string) => (/^[+-]?\d+$/.test(text) ? Number(text) : null);
  assert.deepEqual(checkCaptureSettings(typed, parse), {
    ok: true,
    settings: { blackOffset: 120, whiteOffset: 120, blackPercent: 25, whitePercent: 15, grayOffset: 80, sensitivity: 50 },
  });
  assert.deepEqual(checkCaptureSettings({ ...typed, whitePercent: "0", grayOffset: "300" }, parse), { ok: false, field: "whitePercent", min: 1, max: 100 });
  assert.deepEqual(checkCaptureSettings({ ...typed, grayOffset: "256" }, parse), { ok: false, field: "grayOffset", min: 0, max: 255 });
  assert.deepEqual(checkCaptureSettings({ ...typed, sensitivity: "101" }, parse), { ok: false, field: "sensitivity", min: 0, max: 100 });
  assert.deepEqual(checkCaptureSettings({ ...typed, blackOffset: "" }, parse), { ok: false, field: "blackOffset", min: 0, max: 255 });
  assert.equal(checkCaptureSettings({ ...typed, blackOffset: "0", whiteOffset: "255", sensitivity: "0" }, parse).ok, true);
  assert.equal(
    productIn("EnUs", "captureRange", "Sensitivity", 0, 100),
    "Sensitivity must be a whole number from 0 to 100.",
  );
});

test("a screen capture's picture fills its overlay: a CSS pixel is the display's scale of picture pixels", () => {
  // A 150 % display: 2880 × 1620 physical pixels under a 1920 × 1080 overlay.
  const fit = screenFit({ width: 1920, height: 1080 }, { width: 2880, height: 1620 });
  assert.deepEqual(fit, { scale: 2 / 3, x: 0, y: 0 });
  const toPicture = ([x, y]: Pixel): Pixel => [(x - fit.x) / fit.scale, (y - fit.y) / fit.scale];
  assert.deepEqual(toPicture([960, 540]), [1440, 810]);
  assert.deepEqual(toPicture([1920, 1080]), [2880, 1620]);
  // At 100 % a CSS pixel is a picture pixel.
  assert.deepEqual(screenFit({ width: 2560, height: 1440 }, { width: 2560, height: 1440 }), { scale: 1, x: 0, y: 0 });
  // A picture of another shape stays whole, centred.
  assert.deepEqual(screenFit({ width: 1000, height: 1000 }, { width: 2000, height: 1000 }), { scale: 0.5, x: 0, y: 250 });
});

test("the bar floating over a screen capture moves away from the pointer and the grid, and stays when both edges are busy", () => {
  const zones: Record<"top" | "bottom", Box> = { top: { x: 600, y: -12, w: 720, h: 120 }, bottom: { x: 600, y: 972, w: 720, h: 120 } };
  assert.equal(dockEdge("top", zones, [100, 50], null), "top", "the pointer elsewhere");
  assert.equal(dockEdge("top", zones, [900, 50], null), "bottom", "the pointer under the bar");
  assert.equal(dockEdge("bottom", zones, [900, 50], null), "bottom", "it does not come back while the pointer is there");
  const grid: Box = { x: 700, y: 900, w: 300, h: 150 };
  assert.equal(dockEdge("bottom", zones, null, grid), "top", "the grid under the bar");
  assert.equal(dockEdge("top", zones, [900, 50], grid), "top", "both edges busy: it stays");
  assert.equal(dockEdge("top", zones, null, { x: 100, y: 0, w: 400, h: 400 }), "top", "a grid beside it");
});

test("抓取死活题 参数设置's labels give the range each value is checked against, in every language", () => {
  const labels: [CaptureField, string][] = [
    ["blackOffset", "CaptureTsumeGoSettings.lblBlackOffset"],
    ["whiteOffset", "CaptureTsumeGoSettings.lblWhiteOffset"],
    ["blackPercent", "CaptureTsumeGoSettings.lblBlackPercent"],
    ["whitePercent", "CaptureTsumeGoSettings.lblWhitePercent"],
    ["grayOffset", "CaptureTsumeGoSettings.lblGrayOffset"],
  ];
  for (const [field, key] of labels) {
    const { min, max } = CAPTURE_FIELDS.find((f) => f.field === field)!;
    for (const language of LANGUAGES) {
      const range = tIn(language, key).match(/\((\d+)\s*-\s*(\d+)\)/);
      assert.deepEqual([Number(range?.[1]), Number(range?.[2])], [min, max], `${key} in ${language}`);
    }
  }
});

const PRODUCT_KEYS = [
  "calibTitle", "calibSummary", "calibSensitivity", "calibSensitivityTip", "calibRestart", "calibDone",
  "calibStepCorner", "calibStepDiagonal", "calibStepExtent", "calibAdjustFound", "calibAdjust", "calibKeysFirst", "calibKeys", "calibMoveTip",
  "tsumegoPictureEmpty", "tsumegoPictureUnsupported", "tsumegoPictureTooLarge", "tsumegoPictureTooManyPixels",
  "tsumegoPictureCorrupt", "tsumegoPictureNoClipboard", "tsumegoClipboardUnreadable", "tsumegoPictureFailed", "tsumegoDiscardOnPicture",
  "tsumegoDiscardOnPictureInStudy", "tsumegoDiscardAndImport", "captureRange", "captureRestoreDefaults", "captureHideMain",
  "captureHideMainTip",
];

test("every word of the problem pictures is written in all six languages, with the same placeholders", () => {
  const placeholders = (text: string) => [...text.matchAll(/\{\d+\}/g)].map((m) => m[0]).sort().join();
  for (const key of PRODUCT_KEYS) {
    const chinese = productIn("ZhCn", key);
    for (const language of LANGUAGES) {
      const text = productIn(language, key);
      assert.ok(text && text !== key, `${key} in ${language}`);
      assert.equal(placeholders(text), placeholders(chinese), `${key} placeholders in ${language}`);
    }
    assert.notEqual(productIn("EnUs", key), chinese, `${key} in English`);
  }
  // 分析 > 打开图片 / 粘贴图片识图 and their function search words, each language from its own table.
  const own = productStrings.strings as Record<string, Record<string, string>>;
  for (const id of ["openTsumegoImage", "pasteTsumegoImage"]) {
    for (const key of [`Menu.${id}`, `FunctionSearch.aliases.menu.${id}`, `FunctionSearch.description.menu.${id}`]) {
      for (const language of LANGUAGES) assert.ok(own[language]?.[key], `${key} in ${language}`);
      assert.notEqual(own.EnUs[key], own.ZhCn[key], `${key} in English`);
    }
  }
});
