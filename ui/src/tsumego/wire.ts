const READING_CONTROL = '[data-key^="tsumego.reading."], [data-key^="tsumego.importReading."]';

export function currentReadingWindow(token: string, sender: string, visible: boolean): boolean {
  return visible && !!token && sender === token;
}

export function readingToolKey(key: string): boolean {
  return key.startsWith("tsumego.reading.") || key.startsWith("tsumego.importReading.");
}

export function currentToolInput(input: ToolInput, token: string, version: number, enabled: boolean) {
  return enabled && !!token && input.kind === "action" && input.token === token && input.version === version;
}

/** Stop, resume and trial share one button. Progress alone keeps the same version. */
export function guardProofPress(panel: HTMLElement, version: () => number | undefined) {
  let pressed: number | undefined;
  const action = (event: Event) => event.target instanceof Element && event.target.closest('[data-key="tsumego.proof.action"]');
  panel.addEventListener("pointerdown", event => {
    if (event.button === 0) pressed = action(event) ? version() : undefined;
  }, true);
  panel.addEventListener("click", event => {
    if (!event.detail || !action(event)) return; // Keyboard and relayed activations have their own checks.
    if (pressed === undefined || pressed !== version()) {
      event.preventDefault();
      event.stopImmediatePropagation();
    }
    pressed = undefined;
  }, true);
}

/** A live report can reorder the rows, or turn Stop into Read Again, during a press. */
export function guardReadingPress(panel: HTMLElement, enabled: () => boolean) {
  let pressed: string | undefined;
  let readingPress = false;
  const action = (event: Event) => event.target instanceof Element
    ? event.target.closest<HTMLElement>(READING_CONTROL) : null;
  panel.addEventListener("pointerdown", event => {
    if (event.button !== 0) return;
    const button = action(event);
    readingPress = !!button;
    pressed = enabled() ? button?.dataset.action : undefined;
  }, true);
  panel.addEventListener("click", event => {
    const button = action(event);
    if (!event.detail || (!button && !readingPress)) return;
    if (!pressed || pressed !== button?.dataset.action || !enabled()) {
      event.preventDefault();
      event.stopImmediatePropagation();
    }
    pressed = undefined;
    readingPress = false;
  }, true);
}

/** Full snapshots: sequence orders deliveries; version changes only with actionable state. */
export interface ToolSnapshot {
  token: string;
  version: number;
  sequence: number;
  html: string;
  values: Record<string, string>;
  theme: Record<string, string>;
  styles: Record<string, string>;
  focus: string | null;
  disabled: boolean;
}

export type ToolInput = { kind: "ready"; token?: string } | {
  kind: "action";
  token: string;
  version: number;
  key: string;
  value?: string;
  field?: string;
  event: "click" | "change" | "draft" | "key";
  shift?: boolean;
  ctrl?: boolean;
  alt?: boolean;
  meta?: boolean;
};
