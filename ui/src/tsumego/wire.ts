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

/** The tool can see its draft echoed before Enter, or get no change event at all when
 *  the user types the original number back. Only input starts a new edit. */
export function numberEdits(
  enabled: (field: HTMLInputElement) => boolean,
  send: (field: HTMLInputElement, event: "draft" | "change", value: string, edit: number) => void,
) {
  let serial = 0;
  let edits = new WeakMap<HTMLInputElement, { id: number; sent: boolean }>();
  return {
    bind(field: HTMLInputElement) {
      const commit = () => {
        const edit = edits.get(field);
        if (!edit || edit.sent || !enabled(field)) return;
        edit.sent = true;
        send(field, "change", field.value, edit.id);
      };
      field.addEventListener("input", () => {
        if (!enabled(field)) return;
        const id = ++serial;
        edits.set(field, { id, sent: false });
        send(field, "draft", field.value, id);
      });
      field.addEventListener("keydown", (event) => {
        if (event.key !== "Enter" || event.defaultPrevented || event.isComposing) return;
        event.preventDefault();
        if (!event.repeat) commit();
      });
      field.addEventListener("change", commit);
      field.addEventListener("blur", commit);
    },
    show(field: HTMLInputElement, next: Pick<ToolSnapshot, "values" | "drafts" | "edits">, newVersion: boolean) {
      const key = field.dataset.key!;
      const value = next.values[key];
      if (typeof value !== "string") return;
      const edit = edits.get(field);
      if (edit) {
        // Even identical text may be an older draft. Across a version change keep
        // only the exact edit still held by the main window for this problem.
        const current = next.edits?.[key] === edit.id;
        if (current ? next.drafts.includes(key) : !newVersion) return;
        edits.delete(field);
      }
      if (field.value !== value) field.value = value;
    },
    reset() { edits = new WeakMap(); },
  };
}

/** Full snapshots: sequence orders deliveries; version changes only with actionable state. */
export interface ToolSnapshot {
  token: string;
  version: number;
  sequence: number;
  html: string;
  values: Record<string, string>;
  /** Fields still being edited, as distinct from entered or refused values. */
  drafts: string[];
  /** Last tool edit seen per field, until the problem changes. */
  edits?: Record<string, number>;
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
  edit?: number;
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
