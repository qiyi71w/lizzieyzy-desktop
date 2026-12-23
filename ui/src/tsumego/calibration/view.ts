// The calibration of a board picture (model.ts), as a layer over the whole window: a bar in the
// toolbar's grammar (the grid's size and the stones read, 灵敏度, 重新标定, 取消 | 完成) and the
// picture. On the picture: the step's guide floating at its top, the grid with its stones read
// (yellow dots for black, magenta for white, as 抓取死活题 marks them), the four corner handles
// while adjusting, and a magnifier beside the pointer while marking a point or dragging a corner.
// A right click goes back a step, Escape cancels, Enter finishes. An imported picture is fitted
// under the bar; a screen capture's picture fills its overlay at its own size, frozen, the bar
// and the guide floating over it at the edge away from the work. The source holds the picture
// and reads the stones; this layer holds only the calibration being made and the sensitivity
// draft.
import type { CalibrationGrid, CaptureSettings, CapturedProblem, DetectedGrid } from "../../contract/generated";
import { openModalLayer } from "../../dialogs";
import { stepper } from "../../design/stepper";
import { onThemeChange, token } from "../../design/theme";
import { product } from "../../i18n";
import { CAPTURE_FIELDS } from "./source";
import {
  backCalibration,
  clickCalibration,
  cornerAt,
  dragCorner,
  extentGrid,
  gridCorners,
  restartCalibration,
  sameGrid,
  startCalibration,
  stepGuide,
  stoneCounts,
  dockEdge,
  screenFit,
  type Box,
  type CalibrationState,
  type Edge,
  type Pixel,
} from "./model";
import "./text";
import "./calibration.css";

/** A picture being calibrated and the reading of its stones. */
export interface PictureSource {
  picture(): Promise<ImageBitmap>;
  /** The stones at `grid`, row-major (0 empty, 1 black, 2 white); null when none can be read. */
  preview(grid: CalibrationGrid, settings: CaptureSettings): Promise<number[] | null>;
  problem(grid: CalibrationGrid, direction: number, settings: CaptureSettings): Promise<CapturedProblem>;
}

export interface CalibrationResult {
  problem: CapturedProblem;
  /** 灵敏度 as it was when 完成 was pressed. */
  sensitivity: number;
}

export interface CalibrationOptions {
  /** The picture is the screen under the window (a screen capture): it fills the window at its
   *  own size, and the bar and the guide float over it. */
  screen?: boolean;
  /** Says, without a dialog, that the problem could not be read; the layer stays open. */
  notify(text: string): void;
}

/** A picture the core sends as width and height (little-endian `u32`), then RGBA pixels. */
export function rgbaPicture(bytes: ArrayBuffer): Promise<ImageBitmap> {
  const header = new DataView(bytes, 0, 8);
  const width = header.getUint32(0, true);
  const height = header.getUint32(4, true);
  return createImageBitmap(new ImageData(new Uint8ClampedArray(bytes, 8, width * height * 4), width, height));
}

/** The margin round the fitted picture, and the guide's distance from the top, in CSS pixels. */
const MARGIN = 16;
const GUIDE_TOP = 12;
/** Over a screen picture: the floating bar's distance from the edge, and the room round it the
 *  dragged corner or the grid entering moves it to the other edge. */
const DOCK_GAP = 12;
const DOCK_ROOM = 24;
/** The magnifier's side; it shows the picture twice as large as the layer does, and at least at
 *  twice its own pixels. */
const LENS = 168;
/** A corner handle's half side and how near a press must come to take it, in CSS pixels. */
const HANDLE = 5;
const REACH = 12;
/** Every guide a step shows, its instruction and its keys (as `stepGuide` and `showGuide` pick them). */
const GUIDES = [
  ["calibStepCorner", "calibKeysFirst"],
  ["calibStepDiagonal", "calibKeys"],
  ["calibStepExtent", "calibKeys"],
  ["calibAdjustFound", "calibKeys"],
  ["calibAdjust", "calibKeys"],
] as const;

/** The marks' colours (calibration.css). */
function markColors() {
  return {
    grid: token("--calib-grid"),
    crosshair: token("--calib-crosshair"),
    black: token("--calib-black"),
    white: token("--calib-white"),
    handle: token("--calib-handle"),
    ink: token("--calib-ink"),
    dim: token("--calib-dim"),
  };
}

interface Shown {
  state: CalibrationState;
  /** The grid drawn: the one being adjusted, or step 3's under the pointer. */
  grid: CalibrationGrid | null;
  stones: number[] | null;
  lens: boolean;
  sensitivity: number;
  /** Picture pixel to stage CSS pixel: `stage = offset + picture * scale`. */
  view: { scale: number; x: number; y: number; stage: DOMRect } | null;
  layer: HTMLElement;
}

let shown: Shown | null = null;

/** Calibrates the source's picture, starting from the grid found in it (`found`) or the three
 *  points; resolves to the problem read with 完成, or null when cancelled. `settings` are the saved
 *  recognition settings; 灵敏度 starts from them. */
export async function calibrate(
  source: PictureSource,
  found: DetectedGrid | null,
  settings: CaptureSettings,
  options: CalibrationOptions,
): Promise<CalibrationResult | null> {
  const screen = options.screen ?? false;
  const picture = await source.picture();
  const { promise, resolve } = Promise.withResolvers<CalibrationResult | null>();
  const previous = document.activeElement as HTMLElement | null;
  const draft: CaptureSettings = { ...settings };
  let state = startCalibration(found);
  let cursor: Pixel | null = null;
  let stones: number[] | null = null;
  /** The corner being dragged, the grid as the drag began, and the corner under the pointer. */
  let drag: { corner: number; from: CalibrationGrid } | null = null;
  let hover: number | null = null;
  let colors = markColors();
  /** Until 完成 or 取消 closes this calibration (`shown` follows the one on screen). */
  let open = true;

  const layer = document.createElement("div");
  layer.className = screen ? "calib calib-screen" : "calib";
  layer.dataset.name = "tsumego.calibration";
  layer.setAttribute("role", "dialog");
  layer.setAttribute("aria-modal", "true");
  layer.setAttribute("aria-label", product("calibTitle"));
  // A press on the picture or the bar's text focuses the layer, so Escape and Enter still reach it.
  layer.tabIndex = -1;

  // ---- the bar
  const bar = document.createElement("div");
  bar.className = "calib-bar";
  const title = document.createElement("span");
  title.className = "calib-title";
  title.textContent = product("calibTitle");
  if (screen) title.title = product("calibMoveTip");
  // The summary keeps the room of the longest it says, so the bar wraps alike at every step and the
  // picture under it stays where it is.
  const summary = document.createElement("span");
  summary.className = "calib-summary";
  const summaryText = document.createElement("span");
  summaryText.dataset.name = "calib.summary";
  summaryText.setAttribute("role", "status");
  const summaryRoom = document.createElement("span");
  summaryRoom.setAttribute("aria-hidden", "true");
  summaryRoom.textContent = product("calibSummary", 19, 19, 188, 188);
  summary.append(summaryText, summaryRoom);
  const segment = (key: string, text: string, act: () => void) => {
    const b = document.createElement("button");
    b.type = "button";
    b.className = "tb-pill";
    b.dataset.key = key;
    b.textContent = text;
    b.addEventListener("mousedown", (e) => e.preventDefault());
    b.addEventListener("click", act);
    return b;
  };
  const capsule = (name: string, ...items: HTMLElement[]) => {
    const cap = document.createElement("span");
    cap.className = "tb-cap";
    cap.dataset.name = name;
    cap.append(...items);
    return cap;
  };
  const sensitivityName = product("calibSensitivity");
  const range = CAPTURE_FIELDS.find((f) => f.field === "sensitivity")!;
  const sensitivity = document.createElement("input");
  sensitivity.type = "text";
  sensitivity.inputMode = "numeric";
  sensitivity.className = "tb-input";
  sensitivity.dataset.key = "calib.sensitivity";
  sensitivity.min = String(range.min);
  sensitivity.max = String(range.max);
  sensitivity.step = "5";
  sensitivity.value = String(draft.sensitivity);
  sensitivity.setAttribute("aria-label", sensitivityName);
  sensitivity.title = product("calibSensitivityTip");
  /** Whether the typed 灵敏度 is a whole number in range: an invalid one names the range, and 完成
   *  waits for it (the last valid value typed is not taken in its place). */
  let sensitivityOk = true;
  const applySensitivity = () => {
    const text = sensitivity.value.trim();
    const value = /^\d{1,3}$/.test(text) ? Number(text) : NaN;
    sensitivityOk = value >= range.min && value <= range.max;
    sensitivity.classList.toggle("invalid", !sensitivityOk);
    sensitivity.setAttribute("aria-invalid", String(!sensitivityOk));
    sensitivity.title = sensitivityOk ? product("calibSensitivityTip") : product("captureRange", sensitivityName, range.min, range.max);
    if (!sensitivityOk || value === draft.sensitivity) return;
    draft.sensitivity = value;
    requestPreview();
  };
  sensitivity.addEventListener("input", applySensitivity);
  sensitivity.addEventListener("keydown", (e) => {
    if (e.key === "Enter" && !e.isComposing) {
      e.preventDefault();
      e.stopPropagation();
      applySensitivity();
    }
  });
  const sensitivityGroup = document.createElement("span");
  sensitivityGroup.className = "tb-group";
  sensitivityGroup.title = product("calibSensitivityTip");
  const sensitivityLabel = document.createElement("span");
  sensitivityLabel.className = "tb-label";
  sensitivityLabel.textContent = sensitivityName;
  sensitivityGroup.append(sensitivityLabel, stepper(sensitivity));
  const restart = segment("calib.restart", product("calibRestart"), () => {
    state = restartCalibration();
    stones = null;
    drag = null;
    update();
  });
  const cancel = segment("calib.cancel", product("cancel"), () => finish(null));
  const done = segment("calib.done", product("calibDone"), () => void complete());
  done.classList.add("calib-done");
  const actions = document.createElement("span");
  actions.className = "calib-actions";
  actions.append(capsule("calib.restartCap", restart), capsule("calib.finish", cancel, done));
  bar.append(title, summary, capsule("calib.sensitivityCap", sensitivityGroup), actions);

  // ---- the picture, the guide and the magnifier; over a screen picture the bar and the guide
  // float together (the dock)
  const stage = document.createElement("div");
  stage.className = "calib-stage";
  const canvas = document.createElement("canvas");
  canvas.className = "calib-canvas";
  const g = canvas.getContext("2d")!;
  const guide = document.createElement("div");
  guide.className = "calib-guide";
  guide.dataset.name = "calib.guide";
  guide.setAttribute("role", "status");
  guide.setAttribute("aria-live", "polite");
  const guideStep = document.createElement("span");
  guideStep.className = "calib-guide-step";
  const guideKeys = document.createElement("span");
  guideKeys.className = "calib-guide-keys";
  guide.append(guideStep, guideKeys);
  const lens = document.createElement("canvas");
  lens.className = "calib-lens";
  lens.dataset.name = "calib.lens";
  lens.hidden = true;
  const lg = lens.getContext("2d")!;
  const dock = document.createElement("div");
  dock.className = "calib-dock";
  let edge: Edge = "top";
  if (screen) {
    dock.dataset.edge = edge;
    dock.append(bar, guide);
    stage.append(canvas, dock, lens);
    layer.append(stage);
  } else {
    stage.append(canvas, guide, lens);
    layer.append(bar, stage);
  }
  /** A pointer event on the floating bar, not on the picture. */
  const onDock = (e: Event) => screen && dock.contains(e.target as Node);
  function showGuide() {
    const step = product(stepGuide(state));
    if (guideStep.textContent !== step) guideStep.textContent = step;
    const keys = product(state.step === "corner" ? "calibKeysFirst" : "calibKeys");
    if (guideKeys.textContent !== keys) guideKeys.textContent = keys;
  }

  /** The tallest guide any step shows at the stage's width, measured on a hidden copy. */
  const tallestGuide = () => {
    const probe = guide.cloneNode(true) as HTMLElement;
    probe.removeAttribute("data-name");
    probe.removeAttribute("role");
    probe.removeAttribute("aria-live");
    probe.setAttribute("aria-hidden", "true");
    probe.style.visibility = "hidden";
    stage.append(probe);
    const [step, keys] = probe.children;
    let tallest = 0;
    for (const [s, k] of GUIDES) {
      step.textContent = product(s);
      keys.textContent = product(k);
      tallest = Math.max(tallest, probe.offsetHeight);
    }
    probe.remove();
    return tallest;
  };

  // An imported picture fits below the tallest guide, which floats over the stage but never over
  // the picture, and stays put while the steps' guides change. A screen picture fills the stage.
  const view = () => {
    const box = stage.getBoundingClientRect();
    if (screen) return { ...screenFit(box, picture), stage: box };
    const top = GUIDE_TOP + tallestGuide() + 8;
    const scale = Math.max(0.01, Math.min((box.width - 2 * MARGIN) / picture.width, (box.height - top - MARGIN) / picture.height, 6));
    return {
      scale,
      x: (box.width - picture.width * scale) / 2,
      y: top + (box.height - top - MARGIN - picture.height * scale) / 2,
      stage: box,
    };
  };
  let fit = view();
  const toPicture = (e: MouseEvent): Pixel => [(e.clientX - fit.stage.left - fit.x) / fit.scale, (e.clientY - fit.stage.top - fit.y) / fit.scale];
  const onPicture = (p: Pixel) => p[0] >= 0 && p[1] >= 0 && p[0] <= picture.width && p[1] <= picture.height;

  /** The grid to draw now. */
  const drawnGrid = (): CalibrationGrid | null =>
    state.step === "adjust" ? state.grid : state.step === "extent" && cursor ? extentGrid(state.origin!, state.spacing!, cursor) : null;

  // ---- reading the stones: one request at a time, the latest grid wins
  let reading = false;
  let readAgain = false;
  const requestPreview = () => {
    if (reading) {
      readAgain = true;
      return;
    }
    const grid = drawnGrid();
    if (!grid) {
      stones = null;
      repaint();
      return;
    }
    reading = true;
    const settingsNow = { ...draft };
    void source
      .preview(grid, settingsNow)
      .then((read) => {
        if (open && sameGrid(drawnGrid(), grid)) stones = read;
        else if (open) readAgain = true;
      })
      .catch((e) => console.error("calibration preview", e))
      .finally(() => {
        reading = false;
        repaint();
        if (readAgain && open) {
          readAgain = false;
          requestPreview();
        }
      });
  };

  // ---- drawing
  let painting = false;
  const repaint = () => {
    if (painting) return;
    painting = true;
    requestAnimationFrame(paint);
  };
  const line = (ctx: CanvasRenderingContext2D, x1: number, y1: number, x2: number, y2: number) => {
    ctx.beginPath();
    ctx.moveTo(x1, y1);
    ctx.lineTo(x2, y2);
    ctx.stroke();
  };
  /** The grid, its stones and (while adjusting) its handles on `ctx`, which maps picture pixels
   *  through `at`; `unit` is a CSS pixel in the context's units. */
  const drawGrid = (ctx: CanvasRenderingContext2D, grid: CalibrationGrid, at: (p: Pixel) => Pixel, unit: number, handles: boolean) => {
    const corners = gridCorners(grid).map(at);
    ctx.strokeStyle = colors.grid;
    ctx.lineWidth = 1.5 * unit;
    for (let c = 0; c < grid.columns; c++) {
      const [x, y1] = at([grid.left + c * grid.cell_width, grid.top]);
      line(ctx, x, y1, x, corners[2][1]);
    }
    for (let r = 0; r < grid.rows; r++) {
      const [x1, y] = at([grid.left, grid.top + r * grid.cell_height]);
      line(ctx, x1, y, corners[1][0], y);
    }
    if (stones && stones.length === grid.columns * grid.rows) {
      const [ax] = at([0, 0]);
      const [bx] = at([Math.min(grid.cell_width, grid.cell_height), 0]);
      const radius = Math.max(2 * unit, (bx - ax) * 0.26);
      ctx.lineWidth = unit;
      ctx.strokeStyle = colors.ink;
      for (let r = 0; r < grid.rows; r++) {
        for (let c = 0; c < grid.columns; c++) {
          const stone = stones[r * grid.columns + c];
          if (stone !== 1 && stone !== 2) continue;
          const [x, y] = at([grid.left + c * grid.cell_width, grid.top + r * grid.cell_height]);
          ctx.fillStyle = stone === 1 ? colors.black : colors.white;
          ctx.beginPath();
          ctx.arc(x, y, radius, 0, Math.PI * 2);
          ctx.fill();
          ctx.stroke();
        }
      }
    }
    if (!handles) return;
    corners.forEach(([x, y], k) => {
      const lit = drag?.corner === k || (!drag && hover === k);
      ctx.fillStyle = lit ? colors.grid : colors.handle;
      ctx.strokeStyle = colors.grid;
      ctx.lineWidth = 2 * unit;
      const h = HANDLE * unit;
      ctx.fillRect(x - h, y - h, 2 * h, 2 * h);
      ctx.strokeRect(x - h, y - h, 2 * h, 2 * h);
    });
  };
  /** Step 2's guide: five lines each way from the corner point at the pointer's spacing. */
  const drawGuides = (ctx: CanvasRenderingContext2D, at: (p: Pixel) => Pixel, unit: number) => {
    if (state.step !== "diagonal" || !cursor || !state.origin) return;
    const [ox, oy] = state.origin;
    const dx = cursor[0] - ox;
    const dy = cursor[1] - oy;
    if (Math.abs(dx) < 1 || Math.abs(dy) < 1) return;
    ctx.strokeStyle = colors.grid;
    ctx.lineWidth = 1.5 * unit;
    for (let i = 0; i < 5; i++) {
      const [x1, y1] = at([ox + dx * i, oy]);
      const [x2, y2] = at([ox + dx * i, oy + dy * 4]);
      line(ctx, x1, y1, x2, y2);
      const [x3, y3] = at([ox, oy + dy * i]);
      const [x4, y4] = at([ox + dx * 4, oy + dy * i]);
      line(ctx, x3, y3, x4, y4);
    }
  };
  const paint = () => {
    painting = false;
    if (!open) return;
    const dpr = window.devicePixelRatio || 1;
    const { width, height } = fit.stage;
    if (canvas.width !== Math.round(width * dpr) || canvas.height !== Math.round(height * dpr)) {
      canvas.width = Math.round(width * dpr);
      canvas.height = Math.round(height * dpr);
    }
    g.setTransform(dpr, 0, 0, dpr, 0, 0);
    g.clearRect(0, 0, width, height);
    g.imageSmoothingEnabled = fit.scale < 1;
    g.drawImage(picture, fit.x, fit.y, picture.width * fit.scale, picture.height * fit.scale);
    // The frozen screen, faintly dimmed as Java's translucent overlay dimmed the desktop.
    if (screen) {
      g.fillStyle = colors.dim;
      g.fillRect(fit.x, fit.y, picture.width * fit.scale, picture.height * fit.scale);
    }
    const toStage = (p: Pixel): Pixel => [fit.x + p[0] * fit.scale, fit.y + p[1] * fit.scale];
    const grid = drawnGrid();
    if (grid) drawGrid(g, grid, toStage, 1, state.step === "adjust");
    drawGuides(g, toStage, 1);
    if (state.origin && state.step !== "adjust") {
      const [x, y] = toStage(state.origin);
      g.strokeStyle = colors.grid;
      g.lineWidth = 2;
      g.beginPath();
      g.arc(x, y, 5, 0, Math.PI * 2);
      g.stroke();
    }
    if (cursor && state.step !== "adjust" && onPicture(cursor)) {
      const [x, y] = toStage(cursor);
      g.strokeStyle = colors.crosshair;
      g.lineWidth = 1;
      line(g, 0, y, width, y);
      line(g, x, 0, x, height);
    }
    if (screen) placeDock(toStage);
    paintLens(toStage);
    showGuide();
    const count = grid && stones && stones.length === grid.columns * grid.rows ? stoneCounts(stones) : null;
    const text = grid && count ? product("calibSummary", grid.columns, grid.rows, count.black, count.white) : "";
    if (summaryText.textContent !== text) summaryText.textContent = text;
    const ready = state.step === "adjust";
    done.classList.toggle("disabled", !ready);
    done.setAttribute("aria-disabled", String(!ready));
    restart.classList.toggle("disabled", state.step === "corner");
    restart.setAttribute("aria-disabled", String(state.step === "corner"));
  };
  /** The magnifier: beside the pointer while marking a point, or on a corner handle. */
  const paintLens = (toStage: (p: Pixel) => Pixel) => {
    const wanted = cursor !== null && onPicture(cursor) && (state.step !== "adjust" || drag !== null || hover !== null);
    lens.hidden = !wanted;
    if (!wanted || !cursor) return;
    // At most LENS, and smaller in a small window so it leaves the picture in view.
    const size = Math.round(Math.min(LENS, fit.stage.width * 0.3, fit.stage.height * 0.4));
    const dpr = window.devicePixelRatio || 1;
    const side = Math.round(size * dpr);
    if (lens.width !== side) {
      lens.width = side;
      lens.height = side;
      lens.style.width = lens.style.height = `${size}px`;
    }
    const zoom = Math.max(fit.scale * 2, 2) * dpr;
    const centre = side / 2;
    const at = (p: Pixel): Pixel => [centre + (p[0] - cursor![0]) * zoom, centre + (p[1] - cursor![1]) * zoom];
    lg.setTransform(1, 0, 0, 1, 0, 0);
    lg.fillStyle = token("--ds-stage");
    lg.fillRect(0, 0, side, side);
    lg.imageSmoothingEnabled = false;
    const [ox, oy] = at([0, 0]);
    lg.drawImage(picture, ox, oy, picture.width * zoom, picture.height * zoom);
    const grid = drawnGrid();
    if (grid) drawGrid(lg, grid, at, dpr, state.step === "adjust");
    drawGuides(lg, at, dpr);
    lg.strokeStyle = colors.crosshair;
    lg.lineWidth = dpr;
    line(lg, centre, 0, centre, side);
    line(lg, 0, centre, side, centre);
    // Beside the pointer: the first corner of it with room in the stage and clear of the guide.
    const [sx, sy] = toStage(cursor);
    const gap = 24;
    const g = (screen ? dock : guide).getBoundingClientRect();
    const gx = g.left - fit.stage.left;
    const gy = g.top - fit.stage.top;
    const fits = ([x, y]: Pixel) => x >= 0 && y >= 0 && x + size <= fit.stage.width && y + size <= fit.stage.height
      && (x + size <= gx || x >= gx + g.width || y + size <= gy || y >= gy + g.height);
    const places: Pixel[] = [[sx + gap, sy + gap], [sx - gap - size, sy + gap], [sx + gap, sy - gap - size], [sx - gap - size, sy - gap - size]];
    const [left, top] = places.find(fits) ?? places[0];
    lens.style.left = `${Math.max(0, Math.min(left, fit.stage.width - size))}px`;
    lens.style.top = `${Math.max(0, Math.min(top, fit.stage.height - size))}px`;
  };

  /** Over a screen picture the bar moves to the other edge when the finished grid comes under it,
   *  or the corner being dragged, unless the user has placed it. While points are marked it stays: a
   *  pointer coming near may be on its way to the bar's buttons, and the grid of the last step
   *  follows the pointer. */
  const placeDock = (toStage: (p: Pixel) => Pixel) => {
    if (state.step !== "adjust" || !state.grid || placed) return;
    const { width, height } = fit.stage;
    const w = dock.offsetWidth;
    const h = dock.offsetHeight;
    const zone = (top: number): Box => ({ x: (width - w) / 2 - DOCK_ROOM, y: top - DOCK_ROOM, w: w + 2 * DOCK_ROOM, h: h + 2 * DOCK_ROOM });
    const corners = gridCorners(state.grid).map(toStage);
    const area: Box = { x: corners[0][0], y: corners[0][1], w: corners[3][0] - corners[0][0], h: corners[3][1] - corners[0][1] };
    const aiming = cursor && drag ? toStage(cursor) : null;
    const next = dockEdge(edge, { top: zone(DOCK_GAP), bottom: zone(height - DOCK_GAP - h) }, aiming, area);
    setEdge(next);
  };
  const setEdge = (next: Edge) => {
    if (next === edge) return;
    edge = next;
    dock.dataset.edge = edge;
  };
  // Anything on the bar but a control drags it, to reach a point under it; it stays where it is
  // dropped. The guide keeps to its side towards the middle of the screen, so both stay in view.
  let placed = false;
  let grab: { id: number; dx: number; dy: number } | null = null;
  if (screen) {
    bar.addEventListener("pointerdown", (e) => {
      if (e.button !== 0 || !e.isPrimary || (e.target as Element).closest(".tb-cap")) return;
      const at = bar.getBoundingClientRect();
      grab = { id: e.pointerId, dx: e.clientX - at.left, dy: e.clientY - at.top };
      bar.setPointerCapture(e.pointerId);
    });
    bar.addEventListener("pointermove", (e) => {
      if (e.pointerId !== grab?.id) return;
      placed = true;
      const { left, top, width, height } = fit.stage;
      const w = bar.offsetWidth;
      const h = bar.offsetHeight;
      const x = Math.max(0, Math.min(e.clientX - grab.dx - left, width - w));
      const y = Math.max(0, Math.min(e.clientY - grab.dy - top, height - h));
      setEdge(y + h / 2 < height / 2 ? "top" : "bottom");
      dock.style.left = `${x + w / 2}px`;
      dock.style.top = edge === "top" ? `${y}px` : "auto";
      dock.style.bottom = edge === "bottom" ? `${height - y - h}px` : "auto";
    });
    // However the drag ends, the capture goes with it.
    bar.addEventListener("lostpointercapture", () => { grab = null; });
  }

  const update = () => {
    requestPreview();
    repaint();
  };

  // ---- the pointer
  stage.addEventListener("contextmenu", (e) => {
    e.preventDefault();
    if (drag || onDock(e)) return;
    state = backCalibration(state);
    stones = null;
    update();
  });
  stage.addEventListener("pointerdown", (e) => {
    if (e.button !== 0 || onDock(e)) return;
    const at = toPicture(e);
    cursor = at;
    if (state.step === "adjust" && state.grid) {
      const corner = cornerAt(state.grid, at, REACH / fit.scale);
      if (corner !== null) {
        drag = { corner, from: state.grid };
        stage.setPointerCapture(e.pointerId);
      }
      repaint();
      return;
    }
    if (!onPicture(at)) return;
    state = clickCalibration(state, at);
    update();
  });
  stage.addEventListener("pointermove", (e) => {
    if (!drag && onDock(e)) {
      // Over the bar: no point is aimed at.
      cursor = null;
      hover = null;
      stage.classList.remove("on-handle");
      repaint();
      return;
    }
    cursor = toPicture(e);
    if (drag && state.grid) {
      state = { ...state, grid: dragCorner(drag.from, drag.corner, cursor) };
      requestPreview();
    } else if (state.step === "adjust" && state.grid) {
      hover = cornerAt(state.grid, cursor, REACH / fit.scale);
    } else if (state.step === "extent") {
      requestPreview();
    }
    stage.classList.toggle("on-handle", drag !== null || hover !== null);
    repaint();
  });
  const endDrag = (e: PointerEvent) => {
    if (!drag) return;
    drag = null;
    if (stage.hasPointerCapture(e.pointerId)) stage.releasePointerCapture(e.pointerId);
    update();
  };
  stage.addEventListener("pointerup", endDrag);
  stage.addEventListener("pointercancel", endDrag);
  stage.addEventListener("pointerleave", () => {
    if (drag) return;
    cursor = null;
    hover = null;
    repaint();
  });

  // ---- the keys: Escape cancels, Enter finishes, Tab stays in the bar
  layer.addEventListener("keydown", (e) => {
    e.stopPropagation();
    if (e.isComposing) return;
    if (e.key === "Escape") {
      e.preventDefault();
      finish(null);
    } else if (e.key === "Enter" && !(e.target instanceof HTMLButtonElement)) {
      e.preventDefault();
      void complete();
    } else if (e.key === "Tab") {
      e.preventDefault();
      const items = [...bar.querySelectorAll<HTMLElement>("button, input")].filter((el) => el.getClientRects().length > 0);
      const at = items.indexOf(document.activeElement as HTMLElement);
      const next = at < 0 ? items.at(e.shiftKey ? -1 : 0) : items[(at + (e.shiftKey ? -1 : 1) + items.length) % items.length];
      next?.focus({ focusVisible: true } as FocusOptions);
    } else if ((e.key === "Enter" || e.key === " ") && e.target instanceof HTMLButtonElement) {
      e.preventDefault();
      if (!e.repeat) e.target.click();
    }
  });

  const resized = new ResizeObserver(() => {
    fit = view();
    repaint();
  });
  const stopTheme = onThemeChange(() => {
    colors = markColors();
    repaint();
  });

  let closing = false;
  async function complete() {
    if (closing || state.step !== "adjust" || !state.grid) return;
    if (!sensitivityOk) {
      sensitivity.focus({ focusVisible: true } as FocusOptions);
      return;
    }
    closing = true;
    try {
      const problem = await source.problem(state.grid, state.direction, { ...draft });
      finish({ problem, sensitivity: draft.sensitivity });
    } catch (e) {
      console.error("calibration problem", e);
      options.notify(product("tsumegoPictureFailed"));
      closing = false;
    }
  }
  const closeLayer = openModalLayer(layer);
  function finish(result: CalibrationResult | null) {
    if (!open) return;
    open = false;
    if (shown?.layer === layer) shown = null;
    resized.disconnect();
    stopTheme();
    closeLayer();
    picture.close();
    previous?.focus?.();
    resolve(result);
  }

  shown = {
    get state() {
      return state;
    },
    get grid() {
      return drawnGrid();
    },
    get stones() {
      return stones;
    },
    get lens() {
      return !lens.hidden;
    },
    get sensitivity() {
      return draft.sensitivity;
    },
    get view() {
      return { scale: fit.scale, x: fit.x, y: fit.y, stage: fit.stage };
    },
    layer,
  };
  resized.observe(stage);
  showGuide();
  fit = view();
  done.focus();
  update();
  return promise;
}

/** What the acceptance channel reports of the calibration: its step, the grid drawn and the
 *  stones read, whether the magnifier shows, the guide, where the picture is on the screen
 *  (picture pixel `p` is at `stage.x + view.x + p * view.scale`) and, over a screen picture,
 *  where the floating bar is, or null when none is open. */
export function calibrationReport() {
  if (!shown) return null;
  const { state, grid, stones, view } = shown;
  const box = (e: Element) => {
    const r = e.getBoundingClientRect();
    return { x: Math.round(r.left), y: Math.round(r.top), w: Math.round(r.width), h: Math.round(r.height) };
  };
  const layer = shown.layer;
  return {
    step: state.step,
    detected: state.detected,
    direction: state.direction,
    grid,
    stones,
    counts: stones ? stoneCounts(stones) : null,
    lens: shown.lens,
    sensitivity: shown.sensitivity,
    guide: layer.querySelector(".calib-guide")?.textContent ?? "",
    summary: layer.querySelector('[data-name="calib.summary"]')?.textContent ?? "",
    view: view ? { scale: view.scale, x: view.x + view.stage.left, y: view.y + view.stage.top } : null,
    rect: box(layer),
    guideRect: box(layer.querySelector(".calib-guide")!),
    lensRect: shown.lens ? box(layer.querySelector(".calib-lens")!) : null,
    dock: layer.classList.contains("calib-screen")
      ? { edge: (layer.querySelector<HTMLElement>(".calib-dock")!).dataset.edge, rect: box(layer.querySelector(".calib-dock")!) }
      : null,
    focused: layer.contains(document.activeElement) ? (document.activeElement as HTMLElement).dataset.key ?? null : null,
    controls: [...layer.querySelectorAll<HTMLElement>(".calib-bar button, .calib-bar input")].map((c) => ({
      key: c.dataset.key ?? "",
      disabled: c.getAttribute("aria-disabled") === "true",
      overflows: c.scrollWidth > c.clientWidth + 1,
      box: box(c),
    })),
  };
}
