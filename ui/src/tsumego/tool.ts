import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import { bindSystemPaste, systemPasteKey } from "../chrome/paste";
import { type Attention, bindPanelFocusRing, dismissMenu, dropTyped, focusedControl, menuKey, restoreFocus, trailFollower, watchAttention } from "./interact";
import { guardPress, numberEdits, onPress, type ToolInput, type ToolSnapshot } from "./wire";
import "../design/base.css";
import "../design/stage.css";
import "../design/icons.css";
import "../design/capsule.css";
import "../chrome/windowBar.css";
import "./panel.css";
import "./tool.css";

const HTML = "http://www.w3.org/1999/xhtml";
const SVG = "http://www.w3.org/2000/svg";
const htmlTags: Record<string, true> = { div: true, span: true, button: true, input: true };
const svgTags: Record<string, true> = {
  svg: true, path: true, circle: true, line: true, polyline: true, polygon: true, rect: true,
};
const attributes: Record<string, true> = {
  class: true, id: true, title: true, lang: true, role: true, hidden: true, disabled: true,
  readonly: true, tabindex: true, inputmode: true, min: true, max: true, step: true,
  autocomplete: true, spellcheck: true,
  "data-key": true, "data-name": true, "data-icon": true, "data-function": true,
};
const svgAttributes: Record<string, true> = {
  class: true, "data-icon": true, "aria-hidden": true, viewBox: true, focusable: true, d: true,
  points: true, x: true, y: true, x1: true, x2: true, y1: true, y2: true, cx: true, cy: true,
  r: true, rx: true, ry: true, width: true, height: true, transform: true,
};

// Parse only the main window's local panel projection, in a template that never becomes live.
// Rebuild the allowed markup explicitly, rather than adopting elements or executable attributes.
const template = new DOMParser().parseFromString("<!doctype html>", "text/html").createElement("template");
function renderable(node: Node): node is Element | Text {
  if (node.nodeType === Node.TEXT_NODE) return true;
  return node instanceof Element && (
    (node.namespaceURI === HTML && Object.hasOwn(htmlTags, node.localName)) ||
    (node.namespaceURI === SVG && Object.hasOwn(svgTags, node.localName))
  );
}

function reconcileAttributes(target: Element, source: Element): void {
  for (const name of target.getAttributeNames()) {
    if (name !== "type" && !source.hasAttribute(name)) target.removeAttribute(name);
  }
  for (const { name, value, namespaceURI } of source.attributes) {
    // The minimize tip belongs to the bar: a native title popup can outlive the hidden window.
    if (name === "title" && source.getAttribute("data-key") === "tsumego.minimize") continue;
    const allowed = source.namespaceURI === SVG ? Object.hasOwn(svgAttributes, name) :
      Object.hasOwn(attributes, name) || name.startsWith("aria-");
    if (namespaceURI === null && allowed && target.getAttribute(name) !== value) {
      target.setAttribute(name, value);
    }
  }
}

function identity(node: Element): string | null {
  return node.getAttribute("data-key") ?? node.getAttribute("id") ?? node.getAttribute("data-name");
}

function compatible(target: Node, source: Element | Text): boolean {
  return source instanceof Element
    ? target instanceof Element && target.namespaceURI === source.namespaceURI &&
      target.localName === source.localName && identity(target) === identity(source)
    : target.nodeType === Node.TEXT_NODE;
}

function makeNode(source: Element | Text): Element | Text {
  if (!(source instanceof Element)) return document.createTextNode(source.data);
  const node = document.createElementNS(source.namespaceURI, source.localName);
  if (node instanceof HTMLButtonElement) node.type = "button";
  if (node instanceof HTMLInputElement) {
    node.type = "text";
    numbers.bind(node);
  }
  return node;
}

function reconcile(target: Element, source: Element): void {
  reconcileAttributes(target, source);
  let cursor = target.firstChild;
  for (const incoming of source.childNodes) {
    if (!renderable(incoming)) continue;
    let match = cursor;
    while (match && !compatible(match, incoming)) match = match.nextSibling;
    if (!match) match = makeNode(incoming);
    if (match !== cursor) target.insertBefore(match, cursor);
    if (match instanceof Element && incoming instanceof Element) reconcile(match, incoming);
    else if (match instanceof Text && incoming instanceof Text && match.data !== incoming.data) match.data = incoming.data;
    cursor = match.nextSibling;
  }
  while (cursor) {
    const next = cursor.nextSibling;
    target.removeChild(cursor);
    cursor = next;
  }
}

const panel = document.createElement("div");
let snapshot: ToolSnapshot | null = null;
let applying = false;
let connected = false;
const numbers = numberEdits(
  field => connected && !applying && !snapshot?.disabled && !document.hidden && field.isConnected && !field.disabled,
  (field, event, value, edit) => send({ key: field.dataset.key!, event, value, edit }),
);

function applyTheme({ theme, styles }: ToolSnapshot): void {
  const root = document.documentElement;
  for (const name of root.getAttributeNames()) {
    if (name.startsWith("data-") && !Object.hasOwn(theme, name)) root.removeAttribute(name);
  }
  for (const [name, value] of Object.entries(theme)) {
    if (/^data-[a-z][\w-]*$/.test(name) && root.getAttribute(name) !== value) root.setAttribute(name, value);
  }
  for (let i = root.style.length - 1; i >= 0; i--) {
    const name = root.style.item(i);
    if (name.startsWith("--") && !Object.hasOwn(styles, name)) root.style.removeProperty(name);
  }
  for (const [name, value] of Object.entries(styles)) {
    if (name.startsWith("--") && root.style.getPropertyValue(name) !== value) root.style.setProperty(name, value);
  }
}

function receive(next: ToolSnapshot): void {
  if (!Number.isSafeInteger(next.sequence) || next.sequence <= (snapshot?.sequence ?? -1)) return;
  if (!Number.isSafeInteger(next.version)) return;
  let source: Element | null = null;
  if (next.html !== snapshot?.html) {
    template.innerHTML = next.html;
    source = template.content.firstElementChild;
    if (source?.namespaceURI !== HTML || source.localName !== "div" || !source.classList.contains("ts-panel")) return;
  }

  const newVersion = snapshot === null || next.token !== snapshot.token || next.version !== snapshot.version;
  const resumed = !connected;
  if (!connected || next.token !== snapshot?.token) numbers.reset();
  if (!connected || newVersion || next.disabled !== snapshot?.disabled) lastReport = "";
  window.clearTimeout(retryTimer);
  retryTimer = 0;
  retryDelay = 250;
  connected = true;
  snapshot = next;
  applying = true;
  try {
    const active = document.activeElement;
    const held = focusedControl(panel);
    const selection = active instanceof HTMLInputElement ? [active.selectionStart, active.selectionEnd, active.selectionDirection] as const : null;
    applyTheme(next);
    if (source) reconcile(panel, source);
    const disabled = String(next.disabled);
    if (panel.getAttribute("aria-disabled") !== disabled) panel.setAttribute("aria-disabled", disabled);
    if (!panel.isConnected) document.body.append(panel);
    for (const field of panel.querySelectorAll<HTMLInputElement>("input[data-key]")) {
      numbers.show(field, next, !next.disabled && !field.closest("[hidden]") && !field.disabled);
    }
    if (!next.disabled && next.focus !== null) {
      if (next.focus.keyboard !== undefined) ring.show(next.focus.keyboard);
      const control = panel.querySelector<HTMLElement>(`[data-key="${CSS.escape(next.focus.key)}"]`);
      control?.focus();
    } else {
      // Reordering or removing rows must not strand the keyboard on the document body.
      restoreFocus(panel, held);
      const focus = document.activeElement;
      if (focus instanceof HTMLInputElement && selection && selection[0] !== null && selection[1] !== null) {
        focus.setSelectionRange(selection[0], selection[1], selection[2] ?? undefined);
      }
    }
  } finally {
    applying = false;
  }
  followTrail();
  fit();
  attention.refresh();
  // The main window forgets what is pointed at while this one is away.
  if (resumed || next.focus !== null) attend(attention.current());
  queueReport();
}

let listeningToken: string | null = null;
let unlisten: (() => void) | null = null;
let connecting = false;
let retryTimer = 0;
let retryDelay = 250;
function retry(): void {
  if (connected || retryTimer) return;
  retryTimer = window.setTimeout(() => {
    retryTimer = 0;
    void connect();
  }, retryDelay);
  retryDelay = Math.min(2000, retryDelay * 2);
}

async function connect(): Promise<void> {
  if (connected || connecting) return;
  connecting = true;
  try {
    if (!listeningToken) {
      const token = await invoke<string>("tsumego_tool_input", { input: { kind: "ready" } satisfies ToolInput });
      unlisten?.();
      unlisten = await listen<ToolSnapshot>(`tsumego-tool-data:${token}`, ({ payload }) => {
        if (payload.token === token) receive(payload);
      });
      listeningToken = token;
    }
    // Listen before requesting the full snapshot on this window's private event name.
    await invoke("tsumego_tool_input", { input: { kind: "ready", token: listeningToken } satisfies ToolInput });
  } catch (error) {
    listeningToken = null;
    console.warn("Could not connect the tsumego tool", error);
  } finally {
    connecting = false;
    retry();
  }
}

function disconnected(error: unknown): void {
  if (connected) console.warn("Lost the tsumego tool connection", error);
  connected = false;
  listeningToken = null;
  void connect();
}

// Await only delivery to the relay, not a command or a paint. Independent
// invocations can otherwise start in the reverse of the user's input order.
let delivery = Promise.resolve();

function send(action: Omit<Extract<ToolInput, { kind: "action" }>, "kind" | "token" | "version">): void {
  if (!snapshot || !connected || snapshot.disabled || applying) return;
  const editEpoch = action.edit !== undefined || action.press !== undefined ? snapshot.editEpoch : undefined;
  const input: ToolInput = { kind: "action", token: snapshot.token, version: snapshot.version, editEpoch, ...action };
  delivery = delivery.then(async () => {
    if (connected && snapshot?.token === input.token) await invoke("tsumego_tool_input", { input });
  }).catch(disconnected);
}

/** Tells the main window what the pointer or the keyboard is on. It outlives a version: the rows
 *  may change under a resting pointer. */
function attend(next: Attention): void {
  if (!snapshot || !connected) return;
  const input: ToolInput = { kind: "attention", token: snapshot.token, ...next };
  void invoke("tsumego_tool_input", { input }).catch(disconnected);
}
const ring = bindPanelFocusRing();
const attention = watchAttention(panel, attend);
const followTrail = trailFollower(panel);

function fieldAt(target: EventTarget | null): HTMLInputElement | null {
  return target instanceof HTMLInputElement && target.dataset.key && !target.disabled && !target.readOnly ? target : null;
}

function clickAt(target: EventTarget | null): HTMLElement | null {
  return target instanceof Element ? target.closest<HTMLElement>("button[data-key]:not(:disabled), .ds-stepper-arrows > [data-key]") : null;
}

/** The window's own buttons act on it as the system's do, whatever the panel shows by now. */
const windowRequests: Record<string, "minimize" | "close"> = { "tsumego.minimize": "minimize", "tsumego.close": "close" };
function askWindow(request: { kind: "drag" | "minimize" | "close" } | { kind: "height"; height: number }): void {
  if (!snapshot || !connected) return;
  const token = snapshot.token;
  if (request.kind === "minimize" || request.kind === "close") {
    delivery = delivery.then(async () => {
      if (connected && snapshot?.token === token) await invoke("tsumego_tool_window", { token, request });
    }).catch(disconnected);
  } else void invoke("tsumego_tool_window", { token, request }).catch(disconnected);
}

let height = 0;
/** The window is as high as the whole content; where the screen has no room for it, what scrolls
 *  is not in the panel's own height. Measured without scrollbars: one narrows the text, which may
 *  wrap higher and so keep the bar in a window with room for the content. A part that no longer
 *  scrolls is laid out anew too: the panel may still have the height it had beside its bar. */
function fit(): void {
  const parts = [...panel.querySelectorAll<HTMLElement>(".ts-scroll, .ts-trail")];
  const tops = parts.map((part) => part.scrollTop);
  for (const part of parts) part.style.overflow = "hidden";
  let rest = 0;
  for (const part of parts) rest += part.scrollHeight - part.clientHeight;
  // Scroll heights are rounded: one pixel more leaves nothing to scroll.
  const next = Math.ceil(panel.getBoundingClientRect().height) + (rest && rest + 1);
  for (const part of parts) part.style.overflow = "";
  parts.forEach((part, i) => { if (part.scrollTop !== tops[i]) part.scrollTop = tops[i]; });
  if (!next || next === height) return;
  height = next;
  askWindow({ kind: "height", height });
}

// WebKit can retain :hover across hide/show without a pointerleave. Keep the reset outside
// the reconciled panel so that a new snapshot cannot bring the highlight or tip back.
function resetMinimizeHover(): void {
  document.body.classList.add("ts-hover-reset");
  panel.addEventListener("pointermove", resumeHover);
}

function resumeHover(): void {
  // WebKit can still send the last coordinates after visibilitychange to hidden.
  if (document.hidden) return;
  panel.removeEventListener("pointermove", resumeHover);
  document.body.classList.remove("ts-hover-reset");
}

function click(control: HTMLElement): void {
  const request = windowRequests[control.dataset.key!];
  if (request) {
    if (snapshot?.disabled) return;
    if (request === "minimize") resetMinimizeHover();
    numbers.reset();
    dropTyped(panel);
    askWindow({ kind: request });
    return;
  }
  const active = fieldAt(control.closest(".ds-stepper")?.querySelector("input") ?? null) ?? fieldAt(document.activeElement);
  send({ key: control.dataset.key!, event: "click", ...active && numbers.press(active) });
}

function step(field: HTMLInputElement, up: boolean): void {
  const key = `${field.dataset.key}.${up ? "up" : "down"}`;
  const control = field.parentElement?.querySelector<HTMLElement>(`.ds-stepper-arrows > [data-key="${CSS.escape(key)}"]`);
  if (control) click(control);
}

guardPress(panel, () => connected && !snapshot?.disabled ? snapshot?.version : undefined);
panel.addEventListener("mousedown", (event) => {
  if (clickAt(event.target) || snapshot?.disabled || !connected) event.preventDefault();
});
panel.addEventListener("click", (event) => {
  const control = clickAt(event.target);
  if (control) click(control);
});
onPress(panel, (event) => { dismissMenu(panel, event.target, click); });
// As the main window's bar: the one event of a press that comes whatever the system did with the last.
panel.addEventListener("mousedown", (event) => {
  if (event.button !== 0 || !(event.target instanceof Element) || !event.target.closest(".ts-bar") || event.target.closest("button")) return;
  event.preventDefault();
  if (!snapshot?.disabled) askWindow({ kind: "drag" });
});
panel.addEventListener("wheel", (event) => {
  const field = fieldAt(event.target);
  if (!field || field !== document.activeElement || event.deltaY === 0 || snapshot?.disabled || !connected) return;
  event.preventDefault();
  step(field, event.deltaY < 0);
}, { passive: false });

// Relay the same versioned shortcut as Ctrl+V. Only the main window reads the clipboard.
bindSystemPaste(() => !connected || !!snapshot?.disabled, () => send({ event: "key", key: "KeyV", ctrl: true }));

window.addEventListener("keydown", (event) => {
  if (event.defaultPrevented || event.isComposing) return;
  if (systemPasteKey(event)) return;
  if (connected && !snapshot?.disabled && menuKey(panel, event, click)) {
    event.preventDefault();
    return;
  }
  // X11 can report Shift+Tab as ISO_Left_Tab on the Tab key.
  if (event.key === "Tab" || event.code === "Tab") return;
  if (!connected || snapshot?.disabled) {
    event.preventDefault();
    return;
  }
  if (event.key === "Escape" && !event.altKey && !event.ctrlKey && !event.metaKey && !event.shiftKey) {
    const cancel = panel.querySelector<HTMLButtonElement>('[data-key="tsumego.target.cancel"][aria-disabled="false"]');
    if (cancel?.getClientRects().length) {
      event.preventDefault();
      if (!event.repeat) click(cancel);
      return;
    }
  }
  const target = event.target;
  if (target instanceof HTMLInputElement) {
    const field = fieldAt(target);
    if (field && (event.key === "ArrowUp" || event.key === "ArrowDown")) {
      event.preventDefault();
      step(field, event.key === "ArrowUp");
    }
    return; // Editing keys, including paste, belong to the field alone.
  }
  const { shiftKey: shift, ctrlKey: ctrl, altKey: alt, metaKey: meta } = event;
  const activation = event.key === "Enter" || event.key === " ";
  if (!event.code) return;
  event.preventDefault();
  if (event.repeat && (activation || (event.code === "KeyV" && (ctrl || meta)))) return;
  if (activation && !shift && !ctrl && !alt && !meta && target instanceof HTMLButtonElement) {
    if (!target.disabled && target.dataset.key) click(target);
    return;
  }
  send({ key: event.code, event: "key", shift, ctrl, alt, meta });
});

function box(element: Element) {
  const { left, top, width, height } = element.getBoundingClientRect();
  return { x: Math.round(left), y: Math.round(top), w: Math.round(width), h: Math.round(height) };
}

let reportFrame = 0;
let lastReport = "";
function queueReport(): void {
  if (reportFrame) return;
  reportFrame = requestAnimationFrame(() => {
    reportFrame = 0;
    if (!snapshot || !connected || panel.hidden) return;
    const active = document.activeElement;
    const report = {
      rect: box(panel),
      controls: [...panel.querySelectorAll<HTMLButtonElement | HTMLInputElement>("button, input")]
        .filter((control) => control.getClientRects().length > 0)
        .map((control) => ({
          key: control.dataset.key ?? "",
          tabbable: control.tabIndex >= 0 && !control.disabled,
          pressed: control.getAttribute("aria-pressed"),
          overflows: control.scrollWidth > control.clientWidth + 1,
          box: box(control),
        })),
      focused: active instanceof HTMLElement && document.hasFocus() && panel.contains(active) ? active.dataset.key ?? null : null,
    };
    const serialized = JSON.stringify(report);
    if (lastReport === serialized) return;
    lastReport = serialized;
    const { token, version } = snapshot;
    void invoke("tsumego_tool_input", { input: { kind: "report", token, version, report } }).catch(disconnected);
  });
}

panel.addEventListener("scroll", queueReport, { capture: true, passive: true });
panel.addEventListener("focusin", queueReport);
panel.addEventListener("focusout", queueReport);
window.addEventListener("resize", () => {
  followTrail();
  fit();
  queueReport();
});
window.addEventListener("focus", queueReport);
window.addEventListener("blur", () => {
  dismissMenu(panel, null, click);
  queueReport();
});
document.addEventListener("visibilitychange", () => {
  if (document.hidden) return resetMinimizeHover();
  lastReport = "";
  queueReport();
});
void connect();
