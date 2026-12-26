import type { WindowInfo } from "./channel.ts";

export interface FrameReport {
  bars: number;
  barHeight: number;
  maximize: boolean;
  edges: boolean;
}

/** Compare the native policy with the real window and the page's laid-out controls. */
export function matchesFrame(window: Pick<WindowInfo, "frame" | "decorated" | "resizable">, page: FrameReport,
  platform: "windows" | "linux" | "mac"): boolean {
  const frame = window.frame;
  if (!frame || window.resizable !== frame.scalable || window.decorated !== frame.overlay) return false;
  if (!frame.product_bar) return !frame.overlay && page.bars === 0 && !page.maximize && !page.edges;
  const mac = platform === "mac";
  return frame.overlay === mac && page.bars === 1 && page.barHeight === (mac ? 30 : 32)
    && page.maximize === (!mac && frame.scalable) && page.edges === (platform === "linux" && frame.scalable);
}
