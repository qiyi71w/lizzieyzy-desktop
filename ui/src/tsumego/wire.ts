/** Buttons whose meaning goes with the position or the state they were pressed in. */
const GUARDED = '[data-key="tsumego.proof.action"], [data-key="tsumego.conclusion.play"], [data-key="tsumego.analysis"], [data-key^="tsumego.play."]';

export function currentToolWindow(token: string, sender: string, visible: boolean): boolean {
  return visible && !!token && sender === token;
}

export function currentToolInput(input: ToolInput, token: string, version: number, enabled: boolean) {
  return enabled && !!token && input.kind === "action" && input.token === token && input.version === version;
}

/** Tells where a press begins, once. After the system moved a window by its title bar, WebKitGTK is not
 *  told that the button was let go, and the next press comes without pointerdown. */
export function onPress(target: EventTarget, begin: (event: MouseEvent) => void): void {
  let begun = false;
  target.addEventListener("pointerdown", event => {
    begun = true;
    begin(event as PointerEvent);
  }, true);
  target.addEventListener("mousedown", event => {
    if (!begun) begin(event as MouseEvent);
    begun = false;
  }, true);
}

/** A press counts only when the panel still shows what it was made on: stop, resume and trial share
 *  a button, and a suggested move belongs to its position. Progress alone keeps the same version. */
export function guardPress(panel: HTMLElement, version: () => number | undefined) {
  let pressed: number | undefined;
  const action = (event: Event) => event.target instanceof Element && event.target.closest(GUARDED);
  onPress(panel, event => {
    if (event.button === 0) pressed = action(event) ? version() : undefined;
  });
  panel.addEventListener("click", event => {
    if (!event.detail || !action(event)) return; // Keyboard and relayed activations have their own checks.
    if (pressed === undefined || pressed !== version()) {
      event.preventDefault();
      event.stopImmediatePropagation();
    }
    pressed = undefined;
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
  /** Only a handoff from the workbench carries its input modality. */
  focus: { key: string; keyboard?: boolean } | null;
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
} | {
  kind: "attention";
  token: string;
  list: boolean;
  key: string | null;
};
