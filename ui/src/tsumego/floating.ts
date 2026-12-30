import { invoke } from "@tauri-apps/api/core";
import { emitTo, listen } from "@tauri-apps/api/event";
import { WebviewWindow } from "@tauri-apps/api/webviewWindow";
import { fromTool, shownRecord, state } from "../app";
import { dialogOpen } from "../dialogs";
import { attend } from "./candidates";
import { type Attention, bindPanelFocusRing, dismissMenu, dropTyped, menuKey, NO_ATTENTION, trailFollower, watchAttention } from "./interact";
import { ui } from "./parts";
import { currentToolInput, currentToolWindow, guardPress, type ToolInput, type ToolSnapshot } from "./wire";

interface ToolReport {
  controls: unknown[];
  focused: string | null;
  rect: { x: number; y: number; w: number; h: number };
}

type Message = ToolInput | { kind: "close" | "minimized"; token: string }
  | { kind: "report"; token: string; version: number; report: ToolReport };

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
    (code === "KeyV" && (ctrlKey || metaKey) && !shiftKey)
  )) return;
  const key = code.startsWith("Key") ? code.slice(3) : code === "Space" ? " " : code;
  document.dispatchEvent(new KeyboardEvent("keydown", { code, key, ctrlKey, metaKey, shiftKey, cancelable: true }));
}

export interface FloatingPanel {
  /** A session starts: its own window opens, with the keyboard on `first`. */
  open(first: string): void;
  /** Another page of the session: the keyboard goes to `first`, unless the panel is minimized. */
  turn(first: string): void;
  /** Brings the panel back from minimized, with the keyboard on `first`. */
  restore(first: string): void;
  publish(force?: boolean): void;
  close(): void;
  /** Moves the keyboard to a control, wherever the panel is shown. */
  focus(key: string): void;
  /** Whether `field` holds text typed in the panel's own window and not yet entered. */
  editing(field: HTMLInputElement): boolean;
  /** The text typed in `field` was taken or replaced: it is no draft any more. */
  settled(field: HTMLInputElement): void;
  /** Another problem or study takes the place of the one the typed numbers were for: they go. */
  forget(): void;
  report(): ToolReport | null;
}

/** The main webview owns the real controls. The tool gets their presentation, never a
 *  workbench or file command. Recheck visibility, identity and modality before activation.
 *  `leave` ends the session, for every way of closing the panel. */
export function floatingPanel(panel: HTMLElement, grip: HTMLElement, minimize: HTMLButtonElement, close: HTMLButtonElement, leave: () => void): FloatingPanel {
  const place = overlay(panel, grip);
  const latest = new Map<HTMLInputElement, number>();
  // Drafts are previews. They cannot supersede a confirmation still in transit.
  const previews = new Map<HTMLInputElement, { id: number; value: string }>();
  const presses = new Map<HTMLInputElement, number>();
  let editOwner = "";
  let editEpoch = 0;
  // Hiding expires wire drafts, not commands admitted for the same position.
  let ownerEpoch = 0;
  // A page turn ends admission immediately, even if earlier numbers delay the click.
  let turning = false;
  let numberCommand: Promise<unknown> | undefined;
  let waitingView: { seq: number; resolve: () => void } | undefined;
  const controls = new Map<string, HTMLElement>();
  for (const el of panel.querySelectorAll<HTMLElement>("[data-key]")) controls.set(el.dataset.key!, el);
  const fields = [...panel.querySelectorAll("input")];
  /** Fields holding text typed in the panel's own window and not entered, with what they held before. */
  const drafts = new Map<HTMLInputElement, string>();
  // The stepper emits change only when it actually moves. A draft at a bound stays live.
  for (const field of fields) field.addEventListener("change", () => drafts.delete(field), true);
  let token = "";
  /** A session runs, whether or not the panel is minimized. */
  let running = false;
  let minimized = false;
  let ready = false;
  let opened = false;
  let version = 0;
  let sequence = 0;
  let context = "";
  let report: ToolReport | null = null;
  let stop: (() => void) | undefined;
  let timeout = 0;
  let focus: ToolSnapshot["focus"] = null;
  /** What the pointer or the keyboard is on, as the window showing the panel last said. */
  let attention = NO_ATTENTION;
  let pending = Promise.resolve();

  /** The name the window has. */
  let named = "";

  function native(action: string, nonce = token) {
    const title = panel.getAttribute("aria-label")!;
    if (action === "open") named = title;
    return invoke("tsumego_tool", { action, nonce, title });
  }

  /** The system calls an open window what the panel's title bar does. */
  function rename() {
    const title = panel.getAttribute("aria-label")!;
    if (title === named) return;
    named = title;
    void WebviewWindow.getByLabel("tsumego-tool").then((w) => w?.setTitle(title)).catch(() => console.warn("Tsumego window title failed"));
  }

  // Serialize lifecycle operations. A late open or close must not steal the next session.
  function enqueue(task: () => Promise<void>) {
    const owner = token;
    pending = pending.then(task).catch(() => {
      console.warn("Tsumego operation failed");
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

  /** Shows the panel over the workbench, without its own window. */
  function fallback() {
    if (!running || minimized) return;
    panel.hidden = false;
    place();
    if (focus) controls.get(focus.key)?.focus();
  }

  function recover() {
    release();
    fallback();
  }

  const blocked = () => panel.inert || dialogOpen();

  /** The window must say what it shows; while it is away for a reason of ours it need not. */
  function expectReport() {
    window.clearTimeout(timeout);
    if (token && !report && !minimized) timeout = window.setTimeout(() => suspended || document.hidden ? expectReport() : recover(), 8000);
  }

  /** Nothing is pointed at in a panel that is away or behind a dialog. */
  function regard(next: Attention) {
    attention = next;
    attend(running && !minimized && !blocked() ? attention : NO_ATTENTION);
  }

  function discardDrafts() {
    for (const [field, value] of drafts) field.value = value;
    drafts.clear();
    previews.clear();
    editEpoch++;
  }

  function discardEdits() {
    discardDrafts();
    waitingView?.resolve();
    waitingView = undefined;
    latest.clear();
    presses.clear();
    numberCommand = undefined;
    turning = false;
    ownerEpoch++;
  }

  function minimizedNow() {
    minimized = true;
    discardDrafts();
    report = null;
    window.clearTimeout(timeout);
    regard(NO_ATTENTION);
  }

  // The panel over the workbench is its own document's; in its own window tool.ts does the same.
  const follow = trailFollower(panel);
  const ring = bindPanelFocusRing();
  const watch = watchAttention(panel, (next) => { if (!token) regard(next); });
  const press = (button: HTMLElement) => button.click();
  document.addEventListener("pointerdown", (e) => {
    if (running && !token) dismissMenu(panel, e.target, press);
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
    const away = blocked();
    const next = v && session ? JSON.stringify([v.document.id, v.document.revision, v.position.node, session,
      v.engine.foreground?.instance, ui.second, away],
      function (key, value) {
        return this === proof && key === "used" ? undefined : value;
      }) : "";
    if (next !== context) {
      // A frame replays the same tree into a new document. The session's turn
      // identifies the problem, and the retained node identifies the position.
      const owner = v && session ? JSON.stringify([session.turn, session.mode, session.phase,
        session.problem_to_play, v.position.node, ui.second, away]) : "";
      if (owner !== editOwner) {
        editOwner = owner;
        discardEdits();
      }
      context = next;
      version++;
      dirty = true;
    }
  }

  guardPress(panel, () => {
    updateContext();
    return running && !token && !blocked() ? version : undefined;
  });

  let suspended = false;
  function visibility(show: boolean, activate: boolean) {
    const owner = token;
    enqueue(async () => {
      if (owner !== token || !running || show === suspended) return;
      await native(show ? "show" : "hide");
      if (activate && running && owner === token && !blocked()) await native("focus");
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
    if (!running) return;
    if (token) {
      updateContext();
      if (waitingView && state.view && state.view.seq >= waitingView.seq) {
        waitingView.resolve();
        waitingView = undefined;
      }
    }
    if (minimized) return;
    if (!token) {
      follow();
      watch.refresh();
      return;
    }
    if (!ready || !opened) return;
    rename();
    const away = blocked();
    if (away !== suspended) {
      suspended = away;
      visibility(!away, false);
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
      disabled: away,
      // Whether the main window is maximized says nothing of the panel's own.
      theme: Object.fromEntries([...root.attributes].filter(a => a.name.startsWith("data-") && a.name !== "data-maximized" && a.name !== "data-fullscreen").map(a => [a.name, a.value])),
      styles: Object.fromEntries([...root.style].filter(k => k.startsWith("--ds-")).map(k => [k, root.style.getPropertyValue(k)])),
      values: Object.fromEntries(fields.map(f => [f.dataset.key!, previews.get(f)?.value ?? f.value])),
      editEpoch,
      consumed: Object.fromEntries(Array.from(latest, ([field, id]) =>
        [field.dataset.key!, drafts.has(field) ? id - 1 : id])),
    };
    focus = null;
    post(data);
  }

  function reveal() {
    if (!ready || !opened || !running) return;
    publish(true);
    if (!suspended) visibility(true, true);
  }

  type Action = Extract<ToolInput, { kind: "action" }>;

  function activeField(key: string) {
    const field = controls.get(key);
    return field instanceof HTMLInputElement && field.closest("[hidden]") === panel && !field.disabled ? field : undefined;
  }

  function editable(key: string) {
    const field = activeField(key);
    return field?.readOnly ? undefined : field;
  }

  function currentPress(msg: Action, field: HTMLInputElement): msg is Action & { press: number } {
    const seen = latest.get(field) ?? 0;
    const preview = previews.get(field);
    if (!msg.press || msg.press <= (presses.get(field) ?? 0) || msg.press <= seen) return false;
    if (msg.edit === undefined) return true;
    return typeof msg.value === "string" && msg.edit >= seen && !(preview && msg.press < preview.id && msg.edit === seen);
  }

  function pagePress(msg: Action): Action | undefined {
    const button = controls.get(msg.key);
    if (!(button instanceof HTMLButtonElement) || button.closest("[hidden]") !== panel ||
        button.disabled || button.getAttribute("aria-disabled") === "true") return;
    if (msg.field === undefined) return msg;
    const field = activeField(msg.field);
    if (!field || !currentPress(msg, field)) return;
    // The tool can still report focus after a submission locked the field.
    // Keep the button press alone, even if the field unlocks before execution.
    return field.readOnly ? { ...msg, field: undefined, press: undefined, edit: undefined, value: undefined } : msg;
  }

  function receive(msg: Message, admitted?: number) {
    if (!token || msg.token !== token) return;
    if (msg.kind === "ready") {
      ready = true;
      reveal();
      return;
    }
    if (!running) return;
    if (msg.kind === "close") {
      if (!blocked()) leave();
      return;
    }
    if (msg.kind === "minimized") return minimizedNow();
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
    if (turning && admitted === undefined) return;
    const view = state.view;
    if (!view?.tsumego || blocked()) return publish(true);
    const step = msg.event === "click" && msg.field !== undefined &&
      (msg.key === `${msg.field}.up` || msg.key === `${msg.field}.down`);
    const numeric = step || msg.event === "draft" || msg.event === "change";
    const replaces = msg.event === "click" && controls.get(msg.key)?.dataset.replaces;
    const ordered = numeric || replaces || msg.field !== undefined;
    const page = msg.event === "click" && (msg.key === "tsumego.toTrail" || msg.key === "tsumego.more");
    const confirmed = page || step || msg.event === "change" || !!replaces;
    const retained = admitted !== undefined && confirmed;
    if (minimized && !retained) return;
    if (!retained && (numeric || msg.field !== undefined) && msg.editEpoch !== editEpoch) return publish(true);
    // A preceding edit may advance the version after admission. Preserve only
    // numeric choices and page turns; other presses still need the exact version.
    if (admitted !== undefined && admitted !== ownerEpoch) return publish(true);
    if (!numeric && admitted === undefined && !currentToolInput(msg, token, version, running)) return publish(true);
    // Check at admission and at execution. An intervening confirmation can
    // temporarily make its field read-only while its own answer is pending.
    const action = page && (!retained || !numberCommand) ? pagePress(msg) : msg;
    if (!action) return publish(true);
    if (replaces && controls.get(msg.key)?.getAttribute("aria-disabled") === "true") return publish(true);
    if ((ordered || page) && numberCommand) {
      const owner = ownerEpoch;
      const epoch = editEpoch;
      if (page) turning = true;
      void numberCommand.then(() => {
        if (owner === ownerEpoch && (confirmed || epoch === editEpoch)) {
          if (page) turning = false;
          receive(action, confirmed ? owner : undefined);
        }
      });
      return;
    }
    if (shownRecord() !== view.document.id) return publish(true);
    const before = toolConfirmation;
    toolConfirmation = () => currentToolWindow(token, msg.token, running);
    try {
      const issued = fromTool(view, () => activate(action));
      // A retained step at a bound may leave its old text unconsumed.
      if (retained && action.editEpoch !== editEpoch && action.field) {
        const field = controls.get(action.field);
        if (field instanceof HTMLInputElement && drafts.has(field)) {
          field.value = drafts.get(field)!;
          drafts.delete(field);
        }
      }
      if (issued && ordered) {
        const owner = ownerEpoch;
        const done = issued.then(seq => {
          if (owner !== ownerEpoch || seq === undefined || !state.view || state.view.seq >= seq) return;
          const { promise, resolve } = Promise.withResolvers<void>();
          waitingView = { seq, resolve };
          return promise;
        });
        numberCommand = done;
        void done.then(() => { if (numberCommand === done) numberCommand = undefined; });
      }
    } finally {
      toolConfirmation = before;
    }
    publish(true);
  }

  function activate(msg: Action) {
    // Proof choices and suggested moves are mounted on demand, unlike the permanent controls above.
    const target = controls.get(msg.key) ?? panel.querySelector<HTMLButtonElement>(`button[data-key="${CSS.escape(msg.key)}"]`);
    if (msg.event !== "key" && (!target || target.parentElement?.closest("[hidden]") !== panel || target.hidden)) return;
    const replaces = msg.event === "click" && target?.dataset.replaces;
    if (msg.event === "draft" || msg.event === "change" || msg.field !== undefined) {
      const field = editable(msg.field ?? msg.key);
      if (!field) return;
      const seen = latest.get(field) ?? 0;
      const preview = previews.get(field);
      if (msg.event === "draft") {
        if (msg.edit && msg.edit > (preview?.id ?? seen) && typeof msg.value === "string") {
          previews.set(field, { id: msg.edit, value: msg.value });
        }
        return;
      }
      if (msg.event === "click") {
        if (!currentPress(msg, field)) return;
        presses.set(field, msg.press);
      } else if (!msg.edit) return;
      if (msg.edit !== undefined) {
        if (typeof msg.value !== "string" || msg.edit < seen) return;
        if (msg.edit > seen) {
          if (preview && preview.id <= msg.edit) previews.delete(field);
          latest.set(field, msg.edit);
          drafts.set(field, drafts.get(field) ?? field.value);
          field.value = msg.value;
        }
        if (msg.event === "change" && drafts.has(field)) field.dispatchEvent(new Event("change", { bubbles: true }));
      }
    }
    if (replaces) {
      const field = editable(replaces);
      if (!field) return;
      // The button supplies the value. Consume only the text preceding this
      // press, including an edit carried by the press before its preview.
      const preview = previews.get(field);
      if (preview && (msg.press === undefined || preview.id < msg.press)) {
        latest.set(field, preview.id);
        previews.delete(field);
      }
      const original = drafts.get(field);
      if (original !== undefined) field.value = original;
      drafts.delete(field);
    }
    if (msg.event === "click") target?.click();
    if (msg.event === "key") relayKey(msg);
  }

  minimize.addEventListener("click", () => {
    dropTyped(panel);
    minimizedNow();
    panel.hidden = true;
  });
  close.addEventListener("click", () => {
    dropTyped(panel);
    leave();
  });
  // Paint sets ARIA state even when only visits changed. Do not resend identical controls.
  const changed = new MutationObserver((changes) => {
    if (changes.some(c => c.type !== "attributes" || (c.target as Element).getAttribute(c.attributeName!) !== c.oldValue)) publish(true);
  });
  changed.observe(panel, { subtree: true, attributeOldValue: true, childList: true, characterData: true });
  changed.observe(document.documentElement, { attributeOldValue: true });
  return {
    publish,
    open(first) {
      running = true;
      minimized = suspended = false;
      focus = { key: first, keyboard: ring.visible() };
      version++;
      token = crypto.randomUUID();
      const owner = token;
      enqueue(async () => {
        if (owner !== token) return;
        const unlisten = await listen<Message>(`tsumego-tool-input:${owner}`, e => receive(e.payload));
        if (owner !== token) return unlisten();
        stop = unlisten;
        await native("open");
        if (owner !== token) return;
        opened = true;
        reveal();
      });
      expectReport();
    },
    turn(first) {
      focus = { key: first };
      version++;
      if (!token) return fallback();
      publish(true);
      if (ready && opened && !suspended) visibility(true, true);
    },
    restore(first) {
      minimized = false;
      focus = { key: first, keyboard: ring.visible() };
      version++;
      if (!token) return fallback();
      report = null;
      expectReport();
      publish(true);
      enqueue(async () => { await native("restore"); });
    },
    close() {
      running = false;
      version++;
      panel.hidden = true;
      regard(NO_ATTENTION);
      release();
    },
    focus(key: string) {
      if (token) {
        focus = { key };
        publish(true);
      } else panel.querySelector<HTMLElement>(`[data-key="${CSS.escape(key)}"]`)?.focus();
    },
    editing: (field: HTMLInputElement) => drafts.has(field),
    settled: (field: HTMLInputElement) => { drafts.delete(field); },
    forget() {
      dropTyped(panel);
      discardEdits();
    },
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
    if (e.button !== 0 || !e.isPrimary || (e.target as Element).closest("button")) return;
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
