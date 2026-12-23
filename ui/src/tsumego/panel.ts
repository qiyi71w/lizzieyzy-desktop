// The 死活分析 panel, 局部研究's too, as the workbench sees it: its title bar and window (floating.ts)
// around the content of the session (content.ts). Moving the panel never rebuilds its controls.
import { state } from "../app";
import { setStudyTool, studyToolLit } from "../analysis/region";
import { closesAtStart, windowButton } from "../chrome/windowBar";
import type { TsumegoSessionView } from "../contract/generated";
import { product } from "../i18n";
import { type PanelContent, panelContent } from "./content";
import { type FloatingPanel, floatingPanel } from "./floating";
import { backToRecord } from "./footer";
import { focusedControl, restoreFocus } from "./interact";
import { box, setText, shell, text, ui } from "./parts";
import "./panel.css";

let host: HTMLElement | null = null;
let content: PanelContent | null = null;
const title = text("ts-title");
let floating: FloatingPanel | null = null;

/** Mounts the panel once, retaining focus and drafts across view updates. `boardChanged` repaints
 *  the board for what the panel shows on it. */
export function bindTsumegoPanel(boardChanged: () => void): void {
  const control = (name: "minimize" | "close", key: string, label: string) => {
    const b = windowButton(name);
    b.dataset.key = key;
    // As every button of the panel: the mouse leaves the keyboard, and what is being typed, alone.
    b.addEventListener("mousedown", (e) => e.preventDefault());
    b.title = label;
    b.setAttribute("aria-label", label);
    return b;
  };
  const minimize = control("minimize", "tsumego.minimize", product("tsumegoMinimize"));
  const close = control("close", "tsumego.close", product("tsumegoBack"));
  const buttons = box("window-buttons", minimize, close);
  const bar = box("window-bar ts-bar", text("ts-mark"), title, buttons);
  void closesAtStart().then((start) => {
    if (!start) return;
    buttons.classList.add("leading");
    buttons.prepend(close);
  });
  content = panelContent();
  const panel = box("ts-panel", bar, ...content.elements);
  panel.dataset.name = "tsumegoBar";
  panel.setAttribute("role", "group");
  panel.hidden = true;
  document.getElementById("bottombar")!.before(panel);
  for (const input of panel.querySelectorAll("input")) {
    input.parentElement!.querySelectorAll<HTMLElement>(".ds-stepper-arrows > span").forEach((el, i) => {
      el.dataset.key = `${input.dataset.key}.${i ? "down" : "up"}`;
    });
  }
  host = panel;
  const window = floating = floatingPanel(panel, bar, minimize, close, () => void backToRecord());
  shell.repaint = () => {
    const s = state.view?.tsumego;
    if (s) show(s);
  };
  shell.boardChanged = boardChanged;
  shell.focus = window.focus;
  shell.typing = window.editing;
  shell.settled = window.settled;
}

/** Shows the parts for `s`. A control of the panel over the workbench that goes hands the keyboard
 *  to one beside it, as tool.ts does in the panel's own window. */
function show(s: TsumegoSessionView, held = focusedControl(host!)): void {
  content!.show(s);
  restoreFocus(host!, held);
}

/** The title bar, the system and assistive technology name the panel after what it is for. */
function entitle(s: TsumegoSessionView): void {
  const name = product(s.study ? "tsumegoStudy" : "tsumegoBar");
  setText(title, name);
  if (host!.getAttribute("aria-label") !== name) host!.setAttribute("aria-label", name);
}

let shownState: string | null = null;
/** The problem or study shown (`TsumegoSessionView.turn`), which the numbers typed belong to. */
let shownTurn: number | null = null;

/** Shows, updates or closes the panel for the latest view. A session starting takes the keyboard to
 *  the panel, and so does a change of its mode or phase unless the panel is minimized; either, and
 *  a session ending, forgets the panel's notes, except that 完成 keeps what its answer said, which
 *  may come before this view; leaving 局部研究 puts 框选／追加区域 out. */
export function refreshTsumegoPanel(s: TsumegoSessionView | null): void {
  if (!content || !floating) return;
  const was = shownState;
  shownState = s ? `${s.mode}/${s.phase}` : null;
  if (was !== shownState) {
    if (!(was === "Frame/Editing" && shownState === "Frame/Analyzing")) ui.note = null;
    content.reset();
  }
  const held = focusedControl(host!);
  const turn = s?.turn ?? null;
  if (shownTurn !== turn) {
    shownTurn = turn;
    content.forget();
    floating.forget();
  }
  if (!s?.study) setStudyTool(false);
  if (!s) {
    if (was !== null) floating.close();
    return;
  }
  entitle(s);
  show(s, held);
  if (was === null) floating.open(content.first(s));
  else if (was !== shownState) floating.turn(content.first(s));
  else floating.publish();
}

/** Shift+E and the 死活 button while a session runs: the panel comes back from minimized and takes
 *  the keyboard. */
export function focusTsumegoPanel(): void {
  const s = state.view?.tsumego;
  if (!s || !content) return;
  show(s);
  floating?.restore(content.first(s));
}

/** What the acceptance channel reports of the panel: its box, what each part shows, the control
 *  holding the keyboard, and each control with whether Tab reaches it and whether its label is cut. */
export function tsumegoPanelReport() {
  const remote = floating?.report();
  if (!host || (host.hidden && !remote)) return null;
  const root = host;
  const rect = (e: Element) => {
    const r = e.getBoundingClientRect();
    return { x: Math.round(r.left), y: Math.round(r.top), w: Math.round(r.width), h: Math.round(r.height) };
  };
  /** The part `selector` names, unless it or what holds it is hidden inside the panel. */
  const part = (selector: string, within: Element = root) => {
    const e = within.querySelector<HTMLElement>(selector);
    const hidden = e?.closest("[hidden]");
    return e && (!hidden || hidden === root) ? e : null;
  };
  const named = (name: string) => part(`[data-name="${name}"]`)?.textContent ?? null;
  const analysis = part('[data-name="tsumego.analysis"]');
  const trail = part('[data-name="tsumego.trail"]');
  const target = part('[data-name="tsumego.target"] .ts-target-readout');
  const proof = part('[data-name="tsumego.target"] .ts-proof');
  const proofText = (name: string) => proof?.querySelector(`[data-name="tsumego.proof.${name}"]`)?.textContent ?? "";
  return {
    title: title.textContent,
    rect: rect(root),
    second: ui.second,
    menu: ui.menu,
    badge: named("tsumego.attacker"),
    komi: named("tsumego.komi"),
    studyKomi: named("tsumego.studyKomi"),
    analysis: analysis && {
      engine: named("tsumego.engine") ?? "",
      status: named("tsumego.analysis.status") ?? "",
      action: analysis.querySelector('[data-key="tsumego.analysis"]')?.textContent ?? "",
    },
    turn: named("tsumego.turn"),
    candidates: [...(part('[data-name="tsumego.candidates"]')?.querySelectorAll<HTMLElement>("button") ?? [])]
      .map((row) => ({ key: row.dataset.key, text: Array.from(row.querySelectorAll("span:not([hidden]):not(:has(span))"), (cell) => cell.textContent).filter(Boolean).join(" "), disabled: row.getAttribute("aria-disabled") === "true" })),
    trail: trail && [...trail.children].map((row) => ({
      key: row.querySelector<HTMLElement>("button")!.dataset.key,
      text: row.querySelector("button")!.textContent,
      current: row.classList.contains("current"),
      others: Array.from(row.querySelectorAll<HTMLElement>('[data-key^="tsumego.other."]'), (other) => ({ key: other.dataset.key, text: other.textContent })),
    })),
    conclusion: part('[data-name="tsumego.conclusion"]')?.textContent ?? null,
    target: target ? Array.from(target.children, (line) => line.textContent).filter(Boolean).join("\n") : null,
    proof: proof && {
      status: proofText("status"),
      progress: proofText("progress"),
      action: proofText("action"),
    },
    regionTool: studyToolLit(),
    notes: [...root.querySelectorAll<HTMLElement>(".ts-notes .ts-note")]
      .filter((n) => n.closest("[hidden]") === (root.hidden ? root : null))
      .map((n) => ({ text: n.textContent ?? "", warning: n.classList.contains("warning") })),
    focused: root.contains(document.activeElement) ? (document.activeElement as HTMLElement).dataset.key ?? null : null,
    controls: [...root.querySelectorAll<HTMLButtonElement | HTMLInputElement>("button, input")]
      .filter((c) => c.getClientRects().length > 0)
      .map((c) => ({
        key: c.dataset.key ?? "",
        tabbable: c.tabIndex >= 0 && !c.disabled,
        pressed: c.getAttribute("aria-pressed"),
        overflows: c.scrollWidth > c.clientWidth + 1,
        box: rect(c),
      })),
    ...(remote && { ...remote, window: "tsumego-tool" }),
  };
}
