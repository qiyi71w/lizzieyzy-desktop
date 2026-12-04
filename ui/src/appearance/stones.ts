// How the main board, the 主题外观 preview and the guide's sample draw a stone's shadow and choose
// among its pictures with 立体棋子 (AppearanceSettings.enhancedStones, this product's own), and
// Java's GlassEffectRenderer effects: the stone highlight, the board lighting and the hover glow.

/** The board effects a painter follows (AppearanceSettings): 立体棋子, show-stone-highlight and
 *  show-board-light-gradient. */
export interface BoardEffects {
  enhanced: boolean;
  highlight: boolean;
  boardLight: boolean;
}

/** On Windows the WebView2 traces showed the board canvases painted in software and a GPU-backed
 *  canvas drawn onto them read back at every repaint of the board (about ten a second while an
 *  engine analyses). There the canvases the board copies at every repaint (立体棋子's shadow layer
 *  and the highlighted stones) ask for memory-backed contexts (`willReadFrequently`), which those
 *  traces showed composited without a readback; other platforms keep the default. */
export const BOARD_COPY_CONTEXT: CanvasRenderingContext2DSettings = navigator.userAgent.includes("Windows") ? { willReadFrequently: true } : {};

const white = (alpha: number) => `rgba(255,255,255,${alpha / 255})`;
const black = (alpha: number) => `rgba(0,0,0,${alpha / 255})`;

/** GlassEffectRenderer.drawStoneHighlight (java:268-305) on the stone of `r` centred on
 *  (`cx`, `cy`): a white light around (cx - 0.3r, cy - 0.3r) fading out by 0.6r, then a faint ring
 *  between 0.85r and r, both brighter on white. */
export function drawStoneHighlight(g: CanvasRenderingContext2D, cx: number, cy: number, r: number, isBlack: boolean): void {
  const hx = cx - r * 0.3, hy = cy - r * 0.3;
  const light = g.createRadialGradient(hx, hy, 0, hx, hy, r * 0.6);
  light.addColorStop(0, white(isBlack ? 70 : 180));
  light.addColorStop(0.6, white(isBlack ? 20 : 60));
  light.addColorStop(1, white(0));
  g.fillStyle = light;
  g.beginPath();
  g.ellipse(cx, cy, r, r, 0, 0, Math.PI * 2);
  g.fill();
  const rim = g.createRadialGradient(cx, cy, 0, cx, cy, r);
  rim.addColorStop(0.85, white(0));
  rim.addColorStop(0.95, white(isBlack ? 25 : 50));
  rim.addColorStop(1, white(0));
  g.fillStyle = rim;
  g.fill();
}

/** Each picture's highlighted copies by colour, radius and device size: drawn once, then copied as
 *  Java copies its scaled stone (getScaleStone), so a repaint still costs one image per stone. A
 *  theme's pictures are new images, so the old ones' copies go with them. */
const highlighted = new WeakMap<HTMLImageElement, Map<string, HTMLCanvasElement>>();

/** `img` over the square from (cx - r, cy - r) of side 2r + 1, as the board draws a stone picture,
 *  with drawStoneHighlight over it. */
export function drawHighlightedPicture(g: CanvasRenderingContext2D, img: HTMLImageElement, isBlack: boolean, cx: number, cy: number, r: number): void {
  const side = r * 2 + 1;
  const t = g.getTransform();
  const device = Math.max(1, Math.round(side * Math.hypot(t.a, t.b)));
  const key = `${isBlack ? "b" : "w"}${r}@${device}`;
  let copies = highlighted.get(img);
  if (!copies) highlighted.set(img, (copies = new Map()));
  let copy = copies.get(key);
  if (!copy) {
    // Window resizes leave sizes no board uses any more.
    if (copies.size >= 32) copies.clear();
    copy = document.createElement("canvas");
    copy.width = copy.height = device;
    const c = copy.getContext("2d", BOARD_COPY_CONTEXT)!;
    c.scale(device / side, device / side);
    c.drawImage(img, 0, 0, side, side);
    drawStoneHighlight(c, r, r, r, isBlack);
    copies.set(key, copy);
  }
  g.drawImage(copy, cx - r, cy - r, side, side);
}

/** GlassEffectRenderer.drawBoardLightGradient and drawBoardInnerShadow (java:307-352) over the board
 *  picture's rect: a faint warm-to-cool light from the upper left to the lower right, then shadows
 *  max(w / 80, 4) deep inside the top, left, bottom and right edges. */
export function drawBoardLight(g: CanvasRenderingContext2D, x: number, y: number, w: number, h: number): void {
  const fill = (x0: number, y0: number, x1: number, y1: number, from: string, to: string, rx: number, ry: number, rw: number, rh: number) => {
    const paint = g.createLinearGradient(x0, y0, x1, y1);
    paint.addColorStop(0, from);
    paint.addColorStop(1, to);
    g.fillStyle = paint;
    g.fillRect(rx, ry, rw, rh);
  };
  fill(x, y, x + w, y + h, "rgba(255,255,230,0.098)", "rgba(0,0,20,0.098)", x, y, w, h);
  const depth = Math.max(Math.trunc(w / 80), 4);
  fill(x, y, x, y + depth, black(30), black(0), x, y, w, depth);
  fill(x, y, x + depth, y, black(20), black(0), x, y, depth, h);
  fill(x, y + h - depth, x, y + h, black(0), black(20), x, y + h - depth, w, depth);
  fill(x + w - depth, y, x + w, y, black(0), black(15), x + w - depth, y, depth, h);
}

/** GlassEffectRenderer.drawHoverGlow (java:354-371): a faint white glow of radius 2r round the
 *  stone under the pointer. */
export function drawHoverGlow(g: CanvasRenderingContext2D, cx: number, cy: number, r: number): void {
  const glow = g.createRadialGradient(cx, cy, 0, cx, cy, r * 2);
  glow.addColorStop(0, white(30));
  glow.addColorStop(0.5, white(10));
  glow.addColorStop(1, white(0));
  g.fillStyle = glow;
  g.beginPath();
  g.ellipse(cx, cy, r * 2, r * 2, 0, 0, Math.PI * 2);
  g.fill();
}

/** Which of a stone's `count` pictures point (x, y) shows: always the same one for that point, so
 *  repaints and moves elsewhere never swap it. */
export function stonePicture(count: number, x: number, y: number): number {
  let h = Math.imul(((y & 0xffff) << 16) ^ (x & 0xffff) ^ 0x2545f491, 0x9e3779b1);
  h ^= h >>> 15;
  h = Math.imul(h, 0x85ebca6b);
  h ^= h >>> 13;
  return (h >>> 0) % count;
}

/** A stone's shadow under light from the upper left: a wide soft one cast to the lower right and a
 *  dark one where the stone meets the board. `size` is the theme's shadow-size (default 85), which
 *  scales both. Painted before any stone, so no shadow falls over a neighbouring stone. */
export function softStoneShadow(g: CanvasRenderingContext2D, cx: number, cy: number, r: number, size: number): void {
  const k = size / 85;
  const dx = cx + r * 0.16 * k, dy = cy + r * 0.22 * k, far = r * (1 + 0.38 * k);
  let shade = g.createRadialGradient(dx, dy, r * 0.45, dx, dy, far);
  shade.addColorStop(0, "rgba(30,18,5,0.34)");
  shade.addColorStop(0.55, "rgba(30,18,5,0.16)");
  shade.addColorStop(1, "rgba(30,18,5,0)");
  g.fillStyle = shade;
  g.beginPath();
  g.arc(dx, dy, far, 0, Math.PI * 2);
  g.fill();
  const tx = cx + r * 0.05 * k, ty = cy + r * 0.07 * k, edge = r * (1 + 0.07 * k);
  shade = g.createRadialGradient(tx, ty, r * 0.82, tx, ty, edge);
  shade.addColorStop(0, "rgba(10,5,0,0.55)");
  shade.addColorStop(1, "rgba(10,5,0,0)");
  g.fillStyle = shade;
  g.beginPath();
  g.arc(tx, ty, edge, 0, Math.PI * 2);
  g.fill();
}
