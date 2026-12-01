// The win-rate graph's readout on its axis strip (graph.ts): which readout shows, where it stands
// and which move numbers give way to it. This module imports nothing and its tests run without a
// window.

/** A horizontal extent on the axis strip. */
export interface Span {
  x: number;
  w: number;
}

/** Which readout the axis strip carries: the hovered move's while the pointer is on a move of the
 *  graph, else the current move's while no shown 胜率 panel reads the same values, else none. */
export function readoutKind(hovering: boolean, panelShown: boolean): "hover" | "current" | null {
  if (hovering) return "hover";
  return panelShown ? null : "current";
}

/** A readout `width` wide centred under the guide at `cx` on a strip `room` wide, kept inside it;
 *  a strip narrower than the readout gets it whole, scaled down to fit (`scale` < 1). */
export function readoutSpan(width: number, cx: number, room: number): Span & { scale: number } {
  const scale = Math.min(1, room / width);
  const w = width * scale;
  return { x: Math.max(0, Math.min(room - w, Math.round(cx + 0.5 - w / 2))), w, scale };
}

/** For each move-number label, whether it gives way to the readout: it would stand within `gap`
 *  of it. */
export function labelsYield(labels: readonly Span[], readout: Span | null, gap: number): boolean[] {
  return labels.map((l) => readout !== null && l.x < readout.x + readout.w + gap && readout.x < l.x + l.w + gap);
}
