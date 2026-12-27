import { cssColor, drawChineseClassicMarkers, opaque } from "../appearance/model";
import { drawPreviewStone, previewPicture } from "../appearance/page";
import { appearance } from "../appearance/state";
import type { BoardSize, CapturedProblem } from "../contract/generated";
import { hoshi } from "../workbench/layout";

/** Each crossing owns one square, with half a square of margin at the board edge. */
export function crossing(canvas: HTMLCanvasElement, size: BoardSize, event: MouseEvent) {
  const rect = canvas.getBoundingClientRect();
  return {
    x: Math.floor((event.clientX - rect.left) * size.width / rect.width),
    y: Math.floor((event.clientY - rect.top) * size.height / rect.height),
  };
}

/** Use the same painter for the unplaced grid and the full board. Only the latter
 *  has star points and a frame around the entire crop, including its empty lines. */
export function paintPlacement(canvas: HTMLCanvasElement, problem: CapturedProblem, crop: boolean): void {
  const { width, height } = crop ? problem : problem.size;
  const w = canvas.clientWidth, h = canvas.clientHeight;
  if (!w || !h) return;
  canvas.width = Math.round(w * devicePixelRatio);
  canvas.height = Math.round(h * devicePixelRatio);
  const g = canvas.getContext("2d")!;
  g.scale(canvas.width / w, canvas.height / h);
  const look = appearance();
  if (look?.images.board && !look.theme.usePureBoard) g.drawImage(look.images.board, 0, 0, w, h);
  else if (look) {
    g.fillStyle = cssColor(opaque(look.theme.pureBoardColor));
    g.fillRect(0, 0, w, h);
  }
  const dx = w / width, dy = h / height;
  const cx = (i: number) => (i + 0.5) * dx;
  const cy = (i: number) => (i + 0.5) * dy;
  g.strokeStyle = "rgba(0,0,0,.78)";
  g.beginPath();
  for (let i = 0; i < width; i++) {
    g.moveTo(cx(i), cy(0));
    g.lineTo(cx(i), cy(height - 1));
  }
  for (let i = 0; i < height; i++) {
    g.moveTo(cx(0), cy(i));
    g.lineTo(cx(width - 1), cy(i));
  }
  g.stroke();
  const pitch = Math.min(dx, dy);
  if (!crop && look?.settings.boardStyle === "ChineseClassic") {
    drawChineseClassicMarkers(g, width, height, pitch, cx, cy);
  } else if (!crop) {
    g.fillStyle = "#000";
    for (const [x, y] of hoshi(width, height)) {
      g.beginPath();
      g.arc(cx(x), cy(y), pitch * 0.12, 0, Math.PI * 2);
      g.fill();
    }
  }
  const x = crop ? 0 : problem.x, y = crop ? 0 : problem.y;
  if (x === null || y === null) return;
  if (!crop) {
    const style = getComputedStyle(canvas);
    g.fillStyle = style.getPropertyValue("--ds-scrim");
    g.beginPath();
    g.rect(0, 0, w, h);
    g.rect(x * dx, y * dy, problem.width * dx, problem.height * dy);
    g.fill("evenodd");
    g.strokeStyle = style.getPropertyValue("--ds-accent");
    g.lineWidth = 2;
    g.strokeRect(x * dx + 1, y * dy + 1, problem.width * dx - 2, problem.height * dy - 2);
  }
  const radius = Math.max(1, pitch / 2 - 1);
  problem.stones.forEach((stone, index) => {
    if (!stone) return;
    const col = x + index % problem.width, line = y + Math.floor(index / problem.width);
    const black = stone === 1;
    if (look) {
      const { images, settings, theme } = look;
      const image = previewPicture(black ? images.black : images.white, black ? images.blackVariants : images.whiteVariants, col, line, settings.enhancedStones);
      drawPreviewStone(g, cx(col), cy(line), radius, black, image, theme, settings.showStoneHighlight);
    } else {
      g.fillStyle = black ? "#000" : "#fff";
      g.beginPath();
      g.arc(cx(col), cy(line), radius, 0, Math.PI * 2);
      g.fill();
    }
  });
}
