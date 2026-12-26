import { isDeepStrictEqual } from "node:util";
import type { WindowInfo } from "./channel.ts";

type Platform = "windows" | "linux" | "mac";
type Native = Pick<WindowInfo, "label" | "frame" | "decorated" | "resizable" | "layout"> & {
  overlay?: boolean;
  maximizable?: boolean;
};

export interface FrameReport {
  bars: number;
  barHeight: number;
  maximize: boolean;
  edges: boolean;
}

// Independently specify the exceptions. An ordinary window cannot opt into one just by
// reporting a different policy. GTK can omit any individual window button.
function buttons(layout: string, scalable: boolean) {
  const known = ["minimize", "maximize", "close"];
  let [left = [], right = []] = layout.split(":").map((side) =>
    side.split(",").map((name) => name.trim()).filter((name) => known.includes(name)));
  if (!left.length && !right.length) right = known;
  const keys = (side: string[]) => side.filter((name) => scalable || name !== "maximize").map((name) => `window.${name}`);
  return [keys(left), keys(right)];
}

function expected(window: Native, platform: Platform) {
  const { label, layout } = window;
  const panel = label === "tsumego-tool";
  const board = label === "independent-main" || label === "independent-sub";
  const bare = board || label === "readboard-float" || /^tsumego-capture-\d+-\d+$/.test(label);
  const scalable = board || (!bare && !panel && label !== "batch-table" && label !== "portable-start");
  const overlay = platform === "mac" && !bare && !panel;
  const gtk = platform === "linux";
  if (!window.frame || window.frame.product_bar !== !bare || window.frame.scalable !== scalable
      || window.frame.overlay !== overlay || window.decorated !== overlay
      || window.resizable !== (scalable || (panel && gtk)) || (gtk && layout === null)
      || (platform === "mac" && window.overlay !== overlay)
      || (!bare && !gtk && window.maximizable !== scalable)) return null;
  let [leading, trailing] = buttons(gtk ? layout! : "", scalable);
  if (bare || overlay) leading = trailing = [];
  if (panel) {
    const start = platform === "mac" || leading.includes("window.close");
    leading = start ? ["tsumego.close", "tsumego.minimize"] : [];
    trailing = start ? [] : ["tsumego.minimize", "tsumego.close"];
  }
  return {
    bars: bare ? 0 : 1, barHeight: bare ? 0 : platform === "mac" ? 30 : 32,
    maximize: leading.includes("window.maximize") || trailing.includes("window.maximize"),
    edges: gtk && scalable && !bare, leading, trailing,
  };
}

/** Live scenario checks use the tool's report; the independent journal also checks order. */
export function matchesFrame(window: Native, page: FrameReport, platform: Platform): boolean {
  const want = expected(window, platform);
  return !!want && page.bars === want.bars && page.barHeight === want.barHeight
    && page.maximize === want.maximize && page.edges === want.edges;
}

/** Check each incarnation separately, even when a label closes and reopens between probes.
 *  Ignore startup reports only until the first valid layout for that creation. */
export function checkFrames(journal: string, platform: Platform): void {
  type Event = Native & { page?: FrameReport & { leading: string[]; trailing: string[] } };
  const latest = new Map<string, Event>();
  const mounted = new Set<string>();
  function verify(event: Event) {
    const want = expected(event, platform);
    if (!event.page || !want || !isDeepStrictEqual(want, event.page)) {
      throw new Error(`${event.label}: expected ${JSON.stringify(want)}, measured ${JSON.stringify(event)}`);
    }
  }
  for (const line of journal.trim().split("\n")) {
    const event: Event = JSON.parse(line);
    const previous = latest.get(event.label);
    if (!event.frame) throw new Error(`${event.label}: unclassified window`);
    if (!event.page && previous) verify(previous);
    if (event.page && !previous) throw new Error(`${event.label}: missing creation event`);
    if (!event.page) mounted.delete(event.label);
    else if (mounted.has(event.label)) verify(event);
    else if (isDeepStrictEqual(expected(event, platform), event.page)) mounted.add(event.label);
    latest.set(event.label, event);
  }
  latest.forEach(verify);
}
