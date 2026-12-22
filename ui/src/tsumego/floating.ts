import { invoke } from "@tauri-apps/api/core";
import { emitTo, listen } from "@tauri-apps/api/event";
import { fromTool, shownRecord, state } from "../app";
import { dialogOpen } from "../dialogs";
import { product } from "../i18n";
import { attend } from "./candidates";
import { type Attention, dismissMenu, menuKey, NO_ATTENTION, trailFollower, watchAttention } from "./interact";
import { currentToolInput, currentToolWindow, guardPress, type ToolInput, type ToolSnapshot } from "./wire";

interface ToolReport {
  controls: unknown[];
  focused: string | null;
  rect: { x: number; y: number; w: number; h: number };
}

type Message = ToolInput | { kind: "close" | "detached"; token: string }
  | { kind: "report"; token: string; version: number; report: ToolReport };

let unpinnedHide: (() => void) | null = null;

/** Capture at press time. Recall, pin and session changes supersede a pending click. */
export function trialDismissal() {
  return unpinnedHide;
}

let toolConfirmation: (() => boolean) | undefined;

/** Save with an async action so its answer cannot outlive the tool that opened it. */
export function currentToolConfirmation(): (() => boolean) | undefined {
  return toolConfirmation;
}

function relayKey(action: Extract<ToolInput, { kind: "action" }>) {
  const code = action.key;
  const ctrlKey = !!action.ctrl;
  const metaKey = !!action.meta;
  const shiftKey = !!action.shift;
  if (action.alt || !(
    ["ArrowUp", "ArrowDown", "ArrowLeft", "ArrowRight"].includes(code) ||
    (code === "KeyB" && !ctrlKey && !metaKey) ||
    (["Home", "End", "PageUp", "PageDown", "Enter", "Space"].includes(code) && !ctrlKey && !metaKey && !shiftKey) ||
    (["KeyT", "KeyE"].includes(code) && shiftKey && !ctrlKey && !metaKey) ||
    (code === "KeyV" && (ctrlKey || metaKey) && !shiftKey && state.view?.tsumego?.phase === "Editing")
  )) return;
  const key = code.startsWith("Key") ? code.slice(3) : code === "Space" ? " " : code;
  document.dispatchEvent(new KeyboardEvent("keydown", { code, key, ctrlKey, metaKey, shiftKey, cancelable: true }));
}

export interface FloatingPanel {
  show(reset: boolean, first: string): void;
  publish(force?: boolean): void;
  close(): void;
  /** Moves the keyboard to a control, wherever the panel is shown. */
  focus(key: string): void;
  /** Whether `field` holds text typed in the panel's own window and not yet entered. */
  editing(field: HTMLInputElement): boolean;
  report(): ToolReport | null;
}

/** The main webview owns the real controls. The tool gets their presentation, never a
 *  workbench or file command. Recheck visibility, identity and modality before activation. */
export function floatingPanel(panel: HTMLElement, grip: HTMLElement, pin: HTMLButtonElement, hide: HTMLButtonElement, dock: HTMLButtonElement): FloatingPanel {
  const fallback = overlay(panel, grip);
  const controls = new Map<string, HTMLElement>();
  for (const el of panel.querySelectorAll<HTMLElement>("[data-key]")) controls.set(el.dataset.key!, el);
  const fields = [...panel.querySelectorAll("input")];
  const drafts = new Set<HTMLInputElement>();
  let token = "";
  let visible = false;
  let pinned = true;
  let docked = true;
  let ready = false;
  let opened = false;
  let version = 0;
  let sequence = 0;
  let context = "";
  let report: ToolReport | null = null;
  let stop: (() => void) | undefined;
  let timeout = 0;
  let focus: string | null = null;
  /** What the pointer or the keyboard is on, as the window showing the panel last said. */
  let attention = NO_ATTENTION;
  let pending = Promise.resolve();

  function native(action: string, nonce = token) {
    return invoke<boolean>("tsumego_tool", { action, nonce, title: product("tsumegoBar") });
  }

  // Serialize lifecycle operations. A late open or close must not steal the next session.
  function enqueue(task: () => Promise<void>) {
    const owner = token;
    pending = pending.then(task).catch((error) => {
      console.warn("Tsumego tool:", error);
      if (owner && token === owner) recover();
    });
  }

  function release() {
    const owner = token;
    token = "";
    window.clearTimeout(timeout);
    stop?.();
    stop = undefined;
    ready = opened = false;
    report = null;
    if (owner) enqueue(async () => { await native("close", owner); });
  }

  function recover() {
    release();
    dock.hidden = true;
    if (visible) {
      panel.hidden = false;
      fallback();
      if (focus) controls.get(focus)?.focus();
    }
  }

  /** Nothing is pointed at in a panel that is away or behind a dialog. */
  function regard(next: Attention) {
    attention = next;
    attend(visible && !panel.inert && !dialogOpen() ? attention : NO_ATTENTION);
  }

  // The panel over the workbench is its own document's; in its own window tool.ts does the same.
  const follow = trailFollower(panel);
  const watch = watchAttention(panel, (next) => { if (!token) regard(next); });
  const press = (button: HTMLElement) => button.click();
  document.addEventListener("pointerdown", (e) => {
    if (visible && !token) dismissMenu(panel, e.target, press);
  }, true);
  // Enter and Space press the focused button, once per press, and go no further (Space would
  // toggle the analysis, Enter start it).
  panel.addEventListener("keydown", (e) => {
    if (menuKey(panel, e, press)) {
      e.stopPropagation();
      e.preventDefault();
      return;
    }
    const b = e.target;
    if (!(b instanceof HTMLButtonElement) || (e.key !== "Enter" && e.key !== " ") || e.altKey || e.ctrlKey || e.metaKey || e.shiftKey) return;
    e.stopPropagation();
    e.preventDefault();
    if (!e.repeat && !b.disabled) b.click();
    // A hidden focused button no longer receives auto-repeat. Keep this press local.
    if (panel.hidden && !e.repeat) {
      const swallow = (next: KeyboardEvent) => {
        if (next.code === e.code && next.repeat) {
          next.stopImmediatePropagation();
          next.preventDefault();
        }
      };
      const release = () => {
        document.removeEventListener("keydown", swallow, true);
        document.removeEventListener("keyup", release, true);
        window.removeEventListener("blur", release);
      };
      document.addEventListener("keydown", swallow, true);
      document.addEventListener("keyup", release, true);
      window.addEventListener("blur", release);
    }
  });

  function updateContext() {
    const v = state.view;
    // Progress repaints through the observer.
    const session = v?.tsumego;
    const proof = session?.target?.proof;
    const next = v && session ? JSON.stringify([v.document.id, v.document.revision, v.position.node, session,
      v.engine.foreground?.instance, panel.inert, dialogOpen()],
      function (key, value) {
        return this === proof && key === "used" ? undefined : value;
      }) : "";
    if (next !== context) {
      context = next;
      version++;
      dirty = true;
    }
  }

  guardPress(panel, () => {
    updateContext();
    return visible && !token && !panel.inert && !dialogOpen() ? version : undefined;
  });

  let suspended = false;
  function visibility(show: boolean, activate: boolean) {
    const owner = token;
    enqueue(async () => {
      if (owner !== token || !visible || show === suspended) return;
      await native(show ? "show" : "hide");
      if (activate && visible && owner === token && !panel.inert && !dialogOpen()) await native("focus");
    });
  }
  let dirty = false;
  // One snapshot at a time: a later one overtaking would drop the focus the earlier one gives.
  let sending = false;
  let waiting: ToolSnapshot | null = null;
  function post(data: ToolSnapshot) {
    if (sending) {
      waiting = { ...data, focus: data.focus ?? (waiting?.token === data.token ? waiting.focus : null) };
      return;
    }
    sending = true;
    void emitTo("tsumego-tool", `tsumego-tool-data:${data.token}`, data).catch(() => {
      if (token === data.token) recover();
    }).finally(() => {
      sending = false;
      const next = waiting;
      waiting = null;
      if (next && next.token === token) post(next);
    });
  }
  function publish(force = false) {
    if (visible && !token) {
      follow();
      watch.refresh();
    }
    if (!visible || !token || !ready || !opened) return;
    updateContext();
    const blocked = panel.inert || dialogOpen();
    if (blocked !== suspended) {
      suspended = blocked;
      visibility(!blocked, false);
      regard(attention);
    }
    if (!force && !dirty && !focus) return;
    dirty = false;
    const root = document.documentElement;
    const copy = panel.cloneNode(true) as HTMLElement;
    copy.hidden = false;
    copy.lang = root.lang;
    copy.removeAttribute("style");
    const data: ToolSnapshot = {
      token, version, sequence: ++sequence, html: copy.outerHTML, focus,
      disabled: panel.inert || dialogOpen(),
      theme: Object.fromEntries([...root.attributes].filter(a => a.name.startsWith("data-")).map(a => [a.name, a.value])),
      styles: Object.fromEntries([...root.style].filter(k => k.startsWith("--ds-")).map(k => [k, root.style.getPropertyValue(k)])),
      values: Object.fromEntries(fields.map(f => [f.dataset.key!, f.value])),
    };
    focus = null;
    post(data);
  }

  function reveal() {
    if (!ready || !opened || !visible) return;
    publish(true);
    if (!suspended) visibility(true, true);
  }

  function receive(msg: Message) {
    if (!token || msg.token !== token) return;
    if (msg.kind === "ready") {
      ready = true;
      reveal();
      return;
    }
    if (!visible) return;
    if (msg.kind === "close") return conceal();
    if (msg.kind === "detached") return setDocked(false);
    if (msg.kind === "attention") return regard({ list: msg.list, key: msg.key });
    updateContext();
    if (msg.kind === "report") {
      if (msg.version === version) {
        window.clearTimeout(timeout);
        report = msg.report;
      }
      return;
    }
    if (msg.kind !== "action") return;
    const view = state.view;
    if (!view?.tsumego || panel.inert || dialogOpen() || shownRecord() !== view.document.id) return publish(true);
    if (!currentToolInput(msg, token, version, true)) return publish(true);
    const before = toolConfirmation;
    toolConfirmation = () => currentToolWindow(token, msg.token, visible);
    try {
      fromTool(view, () => activate(msg));
    } finally {
      toolConfirmation = before;
    }
    publish(true);
  }

  function activate(msg: Extract<ToolInput, { kind: "action" }>) {
    // Proof choices and suggested moves are mounted on demand, unlike the permanent controls above.
    const target = controls.get(msg.key) ?? panel.querySelector<HTMLButtonElement>(`button[data-key="${CSS.escape(msg.key)}"]`);
    if (msg.event !== "key" && (!target || target.parentElement?.closest("[hidden]") !== panel || target.hidden)) return;
    const field = controls.get(msg.field ?? msg.key);
    if (field instanceof HTMLInputElement && typeof msg.value === "string" && field.closest("[hidden]") === panel) {
      field.value = msg.value;
      if (msg.event === "draft") drafts.add(field);
      else if (msg.event === "change" || msg.key.startsWith(`${field.dataset.key}.`)) drafts.delete(field);
      if (msg.event === "change") field.dispatchEvent(new Event("change", { bubbles: true }));
    }
    if (msg.event === "click") target?.click();
    if (msg.event === "key") relayKey(msg);
  }

  function setDocked(value: boolean) {
    docked = value;
    dock.textContent = product(value ? "tsumegoDetach" : "tsumegoDock");
  }

  function updatePin() {
    pin.setAttribute("aria-pressed", String(pinned));
    const dismiss = () => { if (unpinnedHide === dismiss) conceal(); };
    unpinnedHide = !pinned && visible ? dismiss : null;
  }

  function conceal() {
    if (!visible) return;
    visible = false;
    version++;
    panel.hidden = true;
    report = null;
    regard(NO_ATTENTION);
    unpinnedHide = null;
    window.clearTimeout(timeout);
    const owner = token;
    if (owner) enqueue(async () => { await native("hide", owner); });
  }

  function show(reset: boolean, first: string) {
    visible = true;
    focus = first;
    version++;
    suspended = false;
    if (reset) {
      pinned = true;
      setDocked(true);
      dock.hidden = false;
      panel.scrollTop = 0;
      token = crypto.randomUUID();
      const owner = token;
      enqueue(async () => {
        if (owner !== token) return;
        const unlisten = await listen<Message>(`tsumego-tool-input:${owner}`, e => receive(e.payload));
        if (owner !== token) return unlisten();
        stop = unlisten;
        const attached = await native("open");
        if (owner !== token) return;
        opened = true;
        setDocked(attached);
        reveal();
      });
    }
    updatePin();
    if (!token) return recover();
    window.clearTimeout(timeout);
    if (!report) timeout = window.setTimeout(recover, 8000);
    if (!reset) reveal();
  }

  pin.addEventListener("click", () => {
    pinned = !pinned;
    updatePin();
  });
  hide.addEventListener("click", conceal);
  dock.addEventListener("click", () => {
    const owner = token;
    enqueue(async () => {
      if (!owner || owner !== token) return;
      const attached = await native(docked ? "detach" : "dock");
      if (owner === token) setDocked(attached);
    });
  });
  // Paint sets ARIA state even when only visits changed. Do not resend identical controls.
  const changed = new MutationObserver((changes) => {
    if (changes.some(c => c.type !== "attributes" || (c.target as Element).getAttribute(c.attributeName!) !== c.oldValue)) publish(true);
  });
  changed.observe(panel, { subtree: true, attributeOldValue: true, childList: true, characterData: true });
  changed.observe(document.documentElement, { attributeOldValue: true });
  return {
    show, publish,
    close() { conceal(); release(); drafts.clear(); },
    focus(key: string) {
      if (token) {
        focus = key;
        publish(true);
      } else panel.querySelector<HTMLElement>(`[data-key="${CSS.escape(key)}"]`)?.focus();
    },
    editing: (field: HTMLInputElement) => drafts.has(field),
    report: () => report,
  };
}

function overlay(panel: HTMLElement, grip: HTMLElement) {
  const main = document.getElementById("main")!;
  let position: { x: number; y: number } | null = null;
  let drag: { id: number; dx: number; dy: number } | null = null;

  function place() {
    if (panel.hidden) return;
    const bounds = main.getBoundingClientRect();
    panel.style.maxHeight = `${bounds.height}px`;
    const x = position?.x ?? window.innerWidth - panel.offsetWidth - 6;
    const y = position?.y ?? bounds.top;
    panel.style.left = `${Math.max(0, Math.min(x, window.innerWidth - panel.offsetWidth))}px`;
    panel.style.top = `${Math.max(bounds.top, Math.min(y, bounds.bottom - panel.offsetHeight))}px`;
  }

  grip.addEventListener("pointerdown", (e) => {
    if (e.button !== 0 || !e.isPrimary) return;
    e.preventDefault();
    drag = { id: e.pointerId, dx: e.clientX - panel.offsetLeft, dy: e.clientY - panel.offsetTop };
    grip.setPointerCapture(e.pointerId);
  });
  grip.addEventListener("pointermove", (e) => {
    if (e.pointerId !== drag?.id) return;
    position = { x: e.clientX - drag.dx, y: e.clientY - drag.dy };
    place();
  });
  grip.addEventListener("lostpointercapture", () => { drag = null; });
  const observer = new ResizeObserver(place);
  observer.observe(main);
  observer.observe(panel);
  window.addEventListener("resize", place);
  return place;
}
