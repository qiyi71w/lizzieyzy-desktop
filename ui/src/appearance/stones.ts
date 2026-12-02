// 立体棋子 (AppearanceSettings.enhancedStones), this product's own: how the main board and the
// 主题外观 preview draw a stone's shadow, choose among its pictures and light each stone when it is on.

/** A point's 32-bit hash: the same input always gives the same value. */
function pointHash(x: number, y: number): number {
  let h = Math.imul(((y & 0xffff) << 16) ^ (x & 0xffff) ^ 0x2545f491, 0x9e3779b1);
  h ^= h >>> 15;
  h = Math.imul(h, 0x85ebca6b);
  h ^= h >>> 13;
  return h >>> 0;
}

/** Which of a stone's `count` pictures point (x, y) shows: always the same one for that point, so
 *  repaints and moves elsewhere never swap it. */
export function stonePicture(count: number, x: number, y: number): number {
  return pointHash(x, y) % count;
}

/** How many looks a lit stone has. Each point shows one, fixed by the point and independent of the
 *  picture it shows, so neighbouring stones of one picture differ while a repaint changes none. */
const LOOKS = 16;

/** One look: the picture turned by `turn` (radians) so its grain runs another way while its own
 *  highlight stays up left; the highlight's strength and size and the shade's strength as factors of
 *  the stone colour's own; the highlight moved by (`dx`, `dy`) radii. */
interface Look {
  turn: number;
  highlight: number;
  size: number;
  shade: number;
  dx: number;
  dy: number;
}

const LOOK_TABLE: Look[] = Array.from({ length: LOOKS }, (_, k) => {
  const unit = (n: number) => pointHash(k, 101 + n) / 0x100000000 - 0.5;
  return { turn: (unit(0) * 50 * Math.PI) / 180, highlight: 1 + unit(1) * 0.4, size: 1 + unit(2) * 0.3, shade: 1 + unit(3) * 0.4, dx: unit(4) * 0.1, dy: unit(5) * 0.1 };
});

/** A stone colour's light, at the strengths of a look factor 1: the highlight up left, the shade down
 *  right (in `shadeRgb`) and the edge, lit up left (`rim`) and darkened down right (`edge`). */
const GLAZE = {
  black: { highlight: 0.36, shade: 0.38, shadeRgb: "0,0,0", rim: 0.28, edge: 0.35 },
  white: { highlight: 0.55, shade: 0.26, shadeRgb: "70,55,30", rim: 0.5, edge: 0.24 },
};

/** The painted looks of each picture (or of the plain stone, keyed by `PLAIN`), by colour, size,
 *  device size and look. A theme's pictures are new images, so the old ones' looks go with them. */
const PLAIN = {};
const looks = new WeakMap<object, Map<string, HTMLCanvasElement>>();

/** A lit stone at point (x, y) over the square from (cx - r, cy - r) of side 2r + 1, where the board
 *  draws a stone picture: `img` turned by the point's look, or with no picture the plain stone (a
 *  black or white disc, the white one outlined max(r / 16, 1)), then lit from the upper left. Each
 *  look is painted once per picture, colour, size and device scale and copied after that, so a
 *  repaint costs one image per stone, as an unlit picture does. */
export function drawLitStone(g: CanvasRenderingContext2D, img: HTMLImageElement | null, black: boolean, cx: number, cy: number, r: number, x: number, y: number): void {
  const side = r * 2 + 1;
  const t = g.getTransform();
  const device = Math.max(1, Math.round(side * Math.hypot(t.a, t.b)));
  const look = pointHash(x ^ 0x5bd1, y ^ 0x3c6e) % LOOKS;
  const key = `${black ? "b" : "w"}${side}@${device}#${look}`;
  let painted = looks.get(img ?? PLAIN);
  if (!painted) looks.set(img ?? PLAIN, (painted = new Map()));
  let canvas = painted.get(key);
  if (!canvas) {
    // Window resizes leave sizes no board uses any more.
    if (painted.size >= 256) painted.clear();
    canvas = paintLitStone(img, black, r, device, LOOK_TABLE[look]);
    painted.set(key, canvas);
  }
  g.drawImage(canvas, cx - r, cy - r, side, side);
}

function paintLitStone(img: HTMLImageElement | null, black: boolean, r: number, device: number, look: Look): HTMLCanvasElement {
  const side = r * 2 + 1;
  const canvas = document.createElement("canvas");
  canvas.width = canvas.height = device;
  const g = canvas.getContext("2d")!;
  const scale = device / side;
  g.setTransform(scale, 0, 0, scale, 0, 0);
  // The picture's square and the plain disc are centred on (r + 0.5, r + 0.5); the white outline,
  // as the board strokes it, on (r, r).
  const m = r + 0.5;
  if (img) {
    g.translate(m, m);
    g.rotate(look.turn);
    g.drawImage(img, -m, -m, side, side);
    g.setTransform(scale, 0, 0, scale, 0, 0);
  } else {
    g.fillStyle = black ? "#000" : "#fff";
    g.beginPath();
    g.arc(m, m, m, 0, Math.PI * 2);
    g.fill();
    if (!black) {
      g.strokeStyle = "#000";
      g.lineWidth = Math.max(r / 16, 1);
      g.beginPath();
      g.arc(r, r, r, 0, Math.PI * 2);
      g.stroke();
    }
  }
  const glaze = black ? GLAZE.black : GLAZE.white;
  g.beginPath();
  g.arc(m, m, r, 0, Math.PI * 2);
  g.clip();
  const shade = g.createRadialGradient(m - r * 0.3, m - r * 0.35, r * 0.35, m - r * 0.1, m - r * 0.12, r * 1.2);
  shade.addColorStop(0, `rgba(${glaze.shadeRgb},0)`);
  shade.addColorStop(1, `rgba(${glaze.shadeRgb},${glaze.shade * look.shade})`);
  g.fillStyle = shade;
  g.fillRect(0, 0, side, side);
  const hx = m - r * (0.36 + look.dx), hy = m - r * (0.42 + look.dy);
  const a = glaze.highlight * look.highlight;
  const highlight = g.createRadialGradient(hx, hy, 0, hx, hy, r * 0.8 * look.size);
  highlight.addColorStop(0, `rgba(255,255,255,${a})`);
  highlight.addColorStop(0.3, `rgba(255,255,255,${a * 0.26})`);
  highlight.addColorStop(1, "rgba(255,255,255,0)");
  g.fillStyle = highlight;
  g.fillRect(0, 0, side, side);
  // The rounded edge: a ring of the outer sixth of the radius.
  g.beginPath();
  g.arc(m, m, r, 0, Math.PI * 2);
  g.arc(m, m, r * 0.84, 0, Math.PI * 2, true);
  g.clip("evenodd");
  const edge = g.createLinearGradient(m - r, m - r, m + r, m + r);
  edge.addColorStop(0, `rgba(255,255,255,${glaze.rim})`);
  edge.addColorStop(0.42, "rgba(255,255,255,0)");
  edge.addColorStop(0.58, "rgba(0,0,0,0)");
  edge.addColorStop(1, `rgba(0,0,0,${glaze.edge})`);
  g.fillStyle = edge;
  g.fillRect(0, 0, side, side);
  return canvas;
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
