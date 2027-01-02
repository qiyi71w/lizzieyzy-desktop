// In-window modal dialogs in the role of Java JOptionPane message / confirm dialogs. While one is
// open the rest of the window is inert and Tab cycles inside the dialog, so neither the mouse nor
// the keyboard reaches the workbench, like a Swing modal dialog.
import { product, t } from "./i18n";
import { icon } from "./design/icons";
import { cancelFirst } from "./design/theme";
import "./design/dialog.css";

const host = () => document.getElementById("dialog")!;
let open = 0;
let dialogId = 0;

const pendingWindowFocus: (() => void)[] = [];

/** A free window added after setModal must also wait for the last modal to close.
 *  Focus it after restoring the opener, just as if it had arrived then. */
export function focusFreeWindow(box: HTMLElement, focus: () => void): void {
  if (open === 0) return focus();
  box.inert = true;
  pendingWindowFocus.push(focus);
}

/** Moves the free window `target` by its title `handle`. */
export function dragBy(handle: HTMLElement, target: HTMLElement): void {
  handle.addEventListener("mousedown", (ev) => {
    if (ev.button !== 0 || (ev.target as HTMLElement).closest("button")) return;
    ev.preventDefault();
    const dx = ev.clientX - target.offsetLeft, dy = ev.clientY - target.offsetTop;
    const move = (e: MouseEvent) => {
      target.style.left = `${e.clientX - dx}px`;
      target.style.top = `${e.clientY - dy}px`;
      // A window placed from the right or the bottom keeps its size.
      target.style.right = target.style.bottom = "auto";
    };
    const up = () => {
      document.removeEventListener("mousemove", move);
      document.removeEventListener("mouseup", up);
    };
    document.addEventListener("mousemove", move);
    document.addEventListener("mouseup", up);
  });
}

/** A modal dialog or layer is open. `except` leaves out one layer (openModalLayer), so a modal
 *  asking about the others does not count itself. */
export function dialogOpen(except?: HTMLElement): boolean {
  return open - (except && except.parentElement === host() ? 1 : 0) > 0;
}

let notices = 0;

/** Utils.showMsgNoModalForTime: the Message window, not modal, closed after `seconds`; each
 *  further one is offset so they stay readable. */
export function timedMessage(text: string, seconds: number): void {
  const box = document.createElement("div");
  box.className = "modal-box timed-notice";
  box.setAttribute("role", "dialog");
  box.setAttribute("aria-label", t("Message.title"));
  box.dataset.freeWindow = "";
  box.dataset.name = "timed.notice";
  box.style.translate = `${(notices % 5) * 16}px ${(notices % 5) * 16}px`;
  notices++;
  const title = document.createElement("div");
  title.className = "modal-title";
  title.textContent = t("Message.title");
  const body = document.createElement("div");
  body.className = "modal-body";
  body.textContent = text;
  box.append(title, body);
  document.body.append(box);
  window.setTimeout(() => box.remove(), seconds * 1000);
}

/** A custom modal layer (the function search) under the same modal state as these dialogs: it
 *  joins the dialog host, only the newest layer or dialog takes input and everything else is
 *  inert. A dialog opened over it gets the input until it closes. Returns the layer's close. */
export function openModalLayer(layer: HTMLElement): () => void {
  const previous = document.activeElement;
  layer.addEventListener("mousedown", keepFocusOnScrim);
  layer.addEventListener("click", focusPressedButton, true);
  host().append(layer);
  host().hidden = false;
  open++;
  setModal();
  let closed = false;
  return () => {
    if (closed) return;
    closed = true;
    const wasTop = layer === host().lastElementChild;
    layer.removeEventListener("mousedown", keepFocusOnScrim);
    layer.removeEventListener("click", focusPressedButton, true);
    layer.remove();
    open--;
    host().hidden = open === 0;
    setModal();
    if (!wasTop) return;
    const owner = host().lastElementChild;
    if (previous instanceof HTMLElement && previous.isConnected && (!owner || owner.contains(previous))) {
      previous.focus({ preventScroll: true });
    }
    // The opener may have disappeared or become disabled while the child was open.
    if (owner && !owner.contains(document.activeElement)) {
      const box = owner.querySelector<HTMLElement>('[role="dialog"]') ?? owner;
      (tabStops(box)[0] ?? box).focus({ preventScroll: true });
    }
    while (open === 0 && pendingWindowFocus.length) pendingWindowFocus.shift()!();
  };
}

function keepFocusOnScrim(e: MouseEvent): void {
  if (e.target === e.currentTarget) e.preventDefault();
}

// WebKit can blur the field without focusing the button that opens the next dialog.
// Give that press an opener before its click handler runs, as keyboard activation has.
function focusPressedButton(e: MouseEvent): void {
  if (document.activeElement === document.body && e.target instanceof Element) {
    e.target.closest("button")?.focus({ preventScroll: true });
  }
}

function tabStops(box: Element): HTMLElement[] {
  // Skip the pointer-only close box, disabled controls and hidden settings pages.
  return [...box.querySelectorAll<HTMLElement>("button, input, textarea, select, summary, a[href], [tabindex='0']")]
    .filter((el) => !el.matches(":disabled, [tabindex='-1']") && !el.closest("[inert]") && el.getClientRects().length > 0);
}

/** A non-modal window that disables the main window while it is shown (WaitForAnalysis
 *  disableOwnerFrame): the workbench is inert, while windows marked `data-free-window` (that
 *  window itself) stay usable, as does the GTP console's own window. Modal dialogs still block
 *  everything. */
let ownerDisabled = false;

export function setOwnerDisabled(disabled: boolean): void {
  ownerDisabled = disabled;
  setModal();
}

export function ownerIsDisabled(): boolean {
  return ownerDisabled;
}

interface Button<T = boolean> {
  label: string;
  value: T;
  primary?: boolean;
  /** Automation key (`data-key`). */
  key?: string;
}

/** A dialog's scrim and box. The box takes the focus a press on its own text gives, and a press on
 *  the scrim leaves the focus where it is, so Escape and Tab always reach the open dialog. */
function modalFrame(className: string): { overlay: HTMLDivElement; box: HTMLDivElement } {
  const overlay = document.createElement("div");
  overlay.className = "modal";
  const box = document.createElement("div");
  box.className = className;
  box.tabIndex = -1;
  overlay.append(box);
  return { overlay, box };
}

/** Shift+Tab on X11 can have a different key (ISO_Left_Tab), but the same code. */
export function isTab(e: KeyboardEvent): boolean {
  return e.key === "Tab" || e.code === "Tab";
}

export function trapTab(e: KeyboardEvent, box: HTMLElement): void {
  if (!isTab(e)) return;
  e.preventDefault();
  cycleFocus(tabStops(box), e.shiftKey);
}

/** Tab and Shift+Tab move among `items`; from the box itself they go to the first or the last.
 *  The dialog moves the focus itself, so it asks for the ring a Tab gives (WebKit shows none for
 *  focus set by script after a pointer press otherwise). */
function cycleFocus(items: HTMLElement[], back: boolean) {
  const at = items.indexOf(document.activeElement as HTMLElement);
  const next = at < 0 ? items.at(back ? -1 : 0) : items[(at + (back ? -1 : 1) + items.length) % items.length];
  next?.focus({ focusVisible: true } as FocusOptions);
}

/** `dismissed` is the answer of Escape and of the title's close box (JOptionPane.CLOSED_OPTION's
 *  role), whose name is `closeLabel`; Enter outside a button and a folded detail's summary chooses
 *  the primary button, else the first, which also has the focus. `buttons` come in Java's order,
 *  the affirmative one first; where the platform puts cancel first (DESIGN.md Buttons) the
 *  affirmative button moves to the end with the one Escape answers before it, whichever of them is
 *  the default. Without an option Escape answers, the primary button moves to the end. */
function show<T>(title: string, body: HTMLElement | string, buttons: Button<T>[], kind: "info" | "warning" | "error", dismissed: T, closeLabel = product("close")): Promise<T> {
  const { promise, resolve } = Promise.withResolvers<T>();
  const { overlay, box } = modalFrame(`modal-box option-dialog ${kind}`);
  box.setAttribute("role", "dialog");
  box.setAttribute("aria-modal", "true");
  box.setAttribute("aria-label", title);
  const head = document.createElement("div");
  head.className = "modal-title";
  head.textContent = title;
  const content = document.createElement("div");
  content.className = "modal-body";
  if (typeof body === "string") {
    content.id = `dialog-description-${++dialogId}`;
    box.setAttribute("aria-describedby", content.id);
    content.textContent = body;
  } else content.append(body);
  const row = document.createElement("div");
  row.className = "modal-buttons";
  const close = (value: T) => {
    closeLayer();
    resolve(value);
  };
  const cancel = buttons.find((b) => b.value === dismissed);
  const affirmative = cancel ? buttons.find((b) => b !== cancel) : buttons.find((b) => b.primary);
  const ordered = cancelFirst ? [...buttons.filter((b) => b !== affirmative && b !== cancel), cancel, affirmative] : buttons;
  for (const b of ordered) {
    if (!b) continue;
    const el = document.createElement("button");
    el.textContent = b.label;
    if (b.primary) el.className = "primary";
    if (b.key) el.dataset.key = b.key;
    el.onclick = () => close(b.value);
    row.append(el);
  }
  box.addEventListener("keydown", (e) => {
    e.stopPropagation();
    // While an input method composes (a name typed in Chinese), Enter commits the text and Escape
    // cancels the composition: the dialog leaves both alone. WebView2 marks these keys
    // `isComposing`; WKWebView sends them as keyCode 229 ("Process") without that flag.
    if (e.isComposing || e.keyCode === 229) return;
    if (e.key === "Escape") close(dismissed);
    // The key's default is cancelled: closing returns the focus to the opener, which would
    // otherwise take the same Enter as a press and open the dialog again.
    if (e.key === "Enter" && !(e.target instanceof HTMLButtonElement) && !(e.target instanceof Element && e.target.matches("summary"))) {
      e.preventDefault();
      close((buttons.find((b) => b.primary) ?? buttons[0]).value);
    }
    // A text taller than the window scrolls between the title and the buttons. The focus is on a
    // button (or the box), which has no use for the keys that scroll a page: they scroll the
    // text. A control inside the content keeps them.
    if ((e.target === box || e.target instanceof HTMLButtonElement) && content.scrollHeight > content.clientHeight) {
      const line = 40;
      const page = Math.max(line, content.clientHeight - line);
      const steps: Record<string, number> = { ArrowDown: line, ArrowUp: -line, PageDown: page, PageUp: -page, End: content.scrollHeight, Home: -content.scrollHeight };
      const by = steps[e.key];
      if (by) {
        e.preventDefault();
        content.scrollBy({ top: by });
      }
    }
    trapTab(e, box);
  });
  head.append(closeBox(() => close(dismissed), closeLabel));
  box.append(head, content, row);
  const closeLayer = openModalLayer(overlay);
  (row.querySelector<HTMLElement>("button.primary") ?? row.querySelector<HTMLElement>("button"))?.focus();
  return promise;
}

let blocked: (() => void) | null = null;

/** `act` runs each time a dialog, a modal layer or a disabled owner makes the page inert. A page
 *  drawing its own window bar keeps its window on screen with it, as the bar is then inert. */
export function whileBlocked(act: () => void): void {
  blocked = act;
}

/** Only the newest dialog takes input; everything else in the window is inert. */
function setModal() {
  for (const el of document.body.children) {
    const free = (el as HTMLElement).hasAttribute("data-free-window");
    if (el !== host()) (el as HTMLElement).inert = open > 0 || (ownerDisabled && !free);
  }
  const overlays = [...host().children] as HTMLElement[];
  overlays.forEach((o, k) => (o.inert = k !== overlays.length - 1));
  if (open > 0 || ownerDisabled) blocked?.();
}

/** JOptionPane.showMessageDialog: it only informs, so its one button is a plain 关闭 (DESIGN.md
 *  Buttons); `close` is that button's text, and the title's close box's name, when the message is
 *  in another language. */
export function message(title: string, text: string | HTMLElement, kind: "info" | "warning" | "error" = "info", close = product("close")): Promise<void> {
  return show(title, text, [{ label: close, value: true }], kind, false, close).then(() => undefined);
}

/** JOptionPane.showConfirmDialog with OK_CANCEL_OPTION. */
export function confirm(title: string, text: string, kind: "info" | "warning" = "warning"): Promise<boolean> {
  return show(title, text, [
    { label: product("ok"), value: true, primary: true },
    { label: product("cancel"), value: false },
  ], kind, false);
}

/** JOptionPane with custom content and two options. With `defaultCancel` the second option is
 *  Java's default option: it has the focus and Enter chooses it. */
export function ask(title: string, body: HTMLElement, ok: string, cancel: string, defaultCancel = false): Promise<boolean> {
  return show(title, body, [
    { label: ok, value: true, primary: !defaultCancel },
    { label: cancel, value: false, primary: defaultCancel },
  ], "warning", false);
}

/** JOptionPane.showOptionDialog: one button per option, `initial` the default option (it has the
 *  focus and Enter chooses it). Each option is its text and automation key. Resolves to the chosen
 *  index, or -1 when the dialog is dismissed. */
export function options(title: string, text: string, choices: [label: string, key: string][], initial: number, kind: "info" | "warning" = "warning"): Promise<number> {
  return show(title, text, choices.map(([label, key], value) => ({ label, key, value, primary: value === initial })), kind, -1);
}

/** A dialog with custom content that only shows something, closed with 关闭 (or the window's own
 *  name for it). */
export function panel(title: string, body: HTMLElement, close = product("close")): Promise<void> {
  return show(title, body, [{ label: close, value: true }], "info", false).then(() => undefined);
}

/** The close box that ends a dialog's title row and closes it as Escape does (DESIGN.md Dialogs).
 *  It is for the pointer: Escape is its key, so Tab passes over it. Automation key `dialog.close`
 *  unless the caller names its own. `label` is its name and tooltip. */
export function closeBox(close: () => void, label = product("close")): HTMLButtonElement {
  const x = document.createElement("button");
  x.type = "button";
  x.className = "modal-close";
  x.tabIndex = -1;
  x.dataset.key = "dialog.close";
  x.setAttribute("aria-label", label);
  x.title = label;
  x.append(icon("close"));
  x.onclick = () => close();
  return x;
}

/** Form dialogs own validation and close timing. Enter in a field the dialog does not handle
 *  itself, or with the focus on the dialog box or its plain content, presses the footer's main
 *  button (getRootPane().setDefaultButton), which validates as a click does; a search field, a
 *  button, a text area or another interactive element keeps its own Enter. The title row ends in
 *  the close box (`closeButton`). The title stays while the content scrolls, and the content's
 *  footer stays at its foot (design/dialog.css). */
export function formPanel(title: string, body: HTMLElement, beforeClose: () => Promise<boolean> = async () => true): { close: () => Promise<void>; closed: Promise<void>; closeButton: HTMLButtonElement } {
  const { overlay, box } = modalFrame("modal-box engine-dialog");
  box.setAttribute("role", "dialog");
  box.setAttribute("aria-modal", "true");
  box.setAttribute("aria-label", title);
  const head = document.createElement("div");
  head.className = "modal-title";
  head.textContent = title;
  const done = Promise.withResolvers<void>();
  let closing = false;
  // A late caller (an answer that arrives after Escape) finds it closed: it counted once.
  let closed = false;
  const close = async () => {
    if (closing || closed) return;
    closing = true;
    try {
      if (!(await beforeClose())) return;
      closed = true;
      closeLayer();
      done.resolve();
    } finally { closing = false; }
  };
  box.addEventListener("keydown", (e) => {
    e.stopPropagation();
    if (e.key === "Escape") { e.preventDefault(); void close(); }
    const target = e.target;
    const field = target instanceof HTMLSelectElement
      || (target instanceof HTMLInputElement && !["search", "button", "submit", "reset", "file"].includes(target.type));
    const plain = target === box
      || (target instanceof HTMLElement && !target.matches("button, input, select, textarea, a[href], [contenteditable], [role]"));
    if (e.key === "Enter" && (field || plain) && !e.defaultPrevented && !e.isComposing) {
      const main = box.querySelector<HTMLButtonElement>(".ds-footer button.primary:not(:disabled)");
      if (main) { e.preventDefault(); main.click(); }
    }
    trapTab(e, box);
  });
  const x = closeBox(() => void close());
  head.append(x);
  box.append(head, body);
  const closeLayer = openModalLayer(overlay);
  // The first control, or the chosen one of its radio group, as Tab into the group would give.
  let first = box.querySelector<HTMLElement>(".modal-title ~ * :is(input:not(:disabled), button:not(:disabled), select:not(:disabled))");
  if (first instanceof HTMLInputElement && first.type === "radio" && !first.checked && first.name) {
    first = box.querySelector<HTMLElement>(`input[type="radio"][name="${CSS.escape(first.name)}"]:checked:not(:disabled)`) ?? first;
  }
  (first ?? box).focus();
  return { close, closed: done.promise, closeButton: x };
}

export function chooseSave(title: string, text: string, save: string, discard: string): Promise<boolean> {
  return show(title, text, [{ label: save, value: true, primary: true }, { label: discard, value: false }], "warning", false);
}
