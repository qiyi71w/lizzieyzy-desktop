// Pointer, focus and scrolling inside the panel, the same in its own window (tool.ts) and floating
// over the workbench (floating.ts): each works on the panel's markup in its own document.
import { onPress } from "./wire";

/** The document receiving the gesture decides whether to show focus. Opening or restoring
 *  the tool hands that decision across with the focus; ordinary refreshes keep it local. */
export function bindPanelFocusRing() {
  let keyboard = false;
  function show(visible: boolean) {
    if (keyboard === visible) return;
    keyboard = visible;
    document.body.classList.toggle("ts-keyboard", visible);
  }
  onPress(document, () => show(false));
  document.addEventListener("keydown", (event) => {
    if (event.key === "Shift" || event.key === "Control" || event.key === "Alt" || event.key === "Meta") return;
    show(true);
  }, true);
  return { visible: () => keyboard, show };
}

/** What the pointer or the keyboard is on in the list of suggested moves. */
export interface Attention {
  /** Either is in the list: its rows keep their places. */
  list: boolean;
  /** The row to preview, the pointer's before the keyboard's. */
  key: string | null;
}

export const NO_ATTENTION: Attention = { list: false, key: null };

const LIST = '[data-name="tsumego.candidates"]';
const visible = (e: Element | null | undefined): e is HTMLElement => e instanceof HTMLElement && e.getClientRects().length > 0;

/** Follows the pointer and the focus. `refresh` reads again after the rows changed under a resting
 *  pointer, which sends no event of its own. */
export function watchAttention(root: HTMLElement, changed: (attention: Attention) => void) {
  let pointer: { x: number; y: number } | null = null;
  let last = NO_ATTENTION;
  function refresh(): void {
    const list = root.querySelector(LIST);
    const within = (e: Element | null) => (list && e && list.contains(e) ? e : null);
    const over = within(pointer && document.elementFromPoint(pointer.x, pointer.y));
    const focused = within(document.hasFocus() ? document.activeElement : null);
    const key = (e: Element | null) => e?.closest<HTMLElement>("[data-key]")?.dataset.key ?? null;
    const next = { list: !!(over || focused), key: key(over) ?? key(focused) };
    if (next.list === last.list && next.key === last.key) return;
    last = next;
    changed(next);
  }
  const at = (e: PointerEvent | null) => {
    pointer = e && { x: e.clientX, y: e.clientY };
    refresh();
  };
  root.addEventListener("pointermove", at);
  root.addEventListener("pointerleave", () => at(null));
  root.addEventListener("focusin", refresh);
  // The next control has the focus only after this event.
  root.addEventListener("focusout", () => queueMicrotask(refresh));
  root.addEventListener("scroll", refresh, { capture: true, passive: true });
  window.addEventListener("focus", refresh);
  window.addEventListener("blur", refresh);
  return { refresh, current: () => last };
}

/** Keeps the shown move of 手顺 in sight: scrolls its list when that move or the room for it
 *  changed, and leaves the list where the user scrolled it otherwise. */
export function trailFollower(root: HTMLElement): () => void {
  let last = "";
  return () => {
    const list = root.querySelector<HTMLElement>('[data-name="tsumego.trail"]');
    const row = list?.querySelector<HTMLElement>('[aria-current="step"]')?.parentElement;
    if (!list || !row || !visible(list)) {
      last = "";
      return;
    }
    const key = `${row.dataset.name}:${list.clientHeight}:${list.scrollHeight}`;
    if (key === last) return;
    last = key;
    const problem = list.firstElementChild as HTMLElement;
    if (row === problem) {
      list.scrollTop = 0;
      return;
    }
    // The problem's row stays at the top and covers what scrolls under it.
    const top = row.offsetTop - problem.offsetHeight;
    const bottom = row.offsetTop + row.offsetHeight - list.clientHeight;
    if (list.scrollTop > top) list.scrollTop = top;
    else if (list.scrollTop < bottom) list.scrollTop = bottom;
  };
}

/** Where the keyboard is, with the menu, the capsule and the group it is in, to be given back by
 *  `restoreFocus` after the controls changed. */
interface Held {
  key: string;
  menu?: string;
  around: (string | undefined)[];
}

export function focusedControl(root: HTMLElement): Held | null {
  const active = document.activeElement;
  if (!(active instanceof HTMLElement) || !root.contains(active) || !active.dataset.key) return null;
  return {
    key: active.dataset.key,
    menu: active.closest(".ts-menu")?.querySelector<HTMLElement>("[aria-haspopup]")?.dataset.key,
    around: [".tb-cap", ".ts-group"].map((kind) => active.closest<HTMLElement>(kind)?.dataset.name),
  };
}

/** The control that had the keyboard, else the menu or a button of the capsule or group it was in,
 *  else the shown move (a suggested move goes with its position), else the first control: never the
 *  document's body. */
export function restoreFocus(root: HTMLElement, held: Held | null): void {
  if (!held) return;
  const active = document.activeElement;
  if (active instanceof HTMLElement && active.dataset.key === held.key && root.contains(active) && visible(active)) return;
  const find = (key: string | undefined) => (key ? root.querySelector(`[data-key="${CSS.escape(key)}"]`) : null);
  const beside = held.around.flatMap((name) => (name ? [...root.querySelectorAll(`[data-name="${CSS.escape(name)}"] button`)] : []));
  const next = [find(held.key), find(held.menu), ...beside, root.querySelector('[aria-current="step"]'), find("tsumego.analysis"),
    ...root.querySelectorAll(".ts-page button")].find(visible);
  next?.focus({ preventScroll: true });
}

/** Lets go of a number typed and not entered, before the panel goes away: a field that is hidden,
 *  or loses the keyboard to a question, enters it. */
export function dropTyped(root: HTMLElement): void {
  const field = document.activeElement;
  if (!(field instanceof HTMLInputElement) || !root.contains(field)) return;
  const drop = (e: Event) => e.stopPropagation();
  root.addEventListener("change", drop, true);
  field.blur();
  root.removeEventListener("change", drop, true);
}

const openMenu = (root: HTMLElement) => root.querySelector<HTMLElement>('[aria-haspopup="menu"][aria-expanded="true"]');

/** Closes the open menu with its own button, unless `target` is in it. */
export function dismissMenu(root: HTMLElement, target: EventTarget | null, press: (button: HTMLElement) => void): boolean {
  const opener = openMenu(root);
  if (!opener || (target instanceof Node && opener.closest(".ts-menu")!.contains(target))) return false;
  // One gesture may ask twice before the panel answers.
  opener.setAttribute("aria-expanded", "false");
  press(opener);
  return true;
}

/** The keys of an open menu: the arrows, Home and End move in it, Escape closes it. */
export function menuKey(root: HTMLElement, e: KeyboardEvent, press: (button: HTMLElement) => void): boolean {
  if (e.ctrlKey || e.metaKey || e.altKey || e.shiftKey) return false;
  if (e.key === "Escape") return dismissMenu(root, null, press);
  const items = [...(openMenu(root)?.closest(".ts-menu")?.querySelectorAll<HTMLElement>('[role="menuitem"]:not([hidden])') ?? [])];
  if (!items.length || !(e.target instanceof Node) || !openMenu(root)!.closest(".ts-menu")!.contains(e.target)) return false;
  const at = items.indexOf(e.target as HTMLElement);
  const next = { ArrowDown: at + 1, ArrowUp: at < 0 ? items.length - 1 : at - 1, Home: 0, End: items.length - 1 }[e.key];
  if (next === undefined) return false;
  items[(next + items.length) % items.length].focus();
  return true;
}
