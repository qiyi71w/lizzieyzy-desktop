// 初始化设置: the first-use guide, a modal stepped dialog over the main window in the frame of the
// 引擎设置 window (its step list at the start, the page, the footer). A first use (the settings say
// it is in progress) opens it at start at the step reached; 设置 > 初始化设置 opens it again from 引擎
// with every step free and nothing ticked. Each page saves with its main button (界面主题 and 棋盘与棋子
// apply as they change); 跳过引导, the close box and Escape end a first use after a confirmation and
// keep what was saved; reopened, 关闭 ends it at once. The core keeps the progress (SetOnboarding).
import { registerViewHandler, run, state } from "../app";
import { COMMANDS } from "../commands";
import type { Onboarding, OnboardingSource, OnboardingStep } from "../contract/generated";
import { icon } from "../design/icons";
import { closeBox, dialogOpen, isTab, openModalLayer, options, trapTab } from "../dialogs";
import { openSettingsAt } from "../engine/settingsTargets";
import { product, t } from "../i18n";
import { folderChanging, openEngineSettings as openEngineWindow } from "../setup/dialog";
import { phaseText } from "../setup/locationText";
import { analysisStep } from "./analysis";
import { doneStep } from "./done";
import { byteProgress, downloadTask, onDownloadChange } from "./download";
import { engineStep } from "./engine";
import { graphStep } from "./graph";
import { importStep } from "./importStep";
import { boardStep, interfaceStep } from "./looks";
import { rulesStep } from "./rules";
import { el, STEP_ORDER, type GuideContext, type Step, type StepFactory } from "./step";
import { welcomeStep } from "./welcome";
import "../setup/setup.css";
import "./onboarding.css";
import "./text";

const PAGES: Record<OnboardingStep, { title: string; build: StepFactory }> = {
  Welcome: { title: "obStepWelcome", build: welcomeStep },
  Import: { title: "obStepImport", build: importStep },
  Engine: { title: "obStepEngine", build: engineStep },
  Rules: { title: "obStepRules", build: rulesStep },
  Interface: { title: "obStepInterface", build: interfaceStep },
  Board: { title: "obStepBoard", build: boardStep },
  Graph: { title: "obStepGraph", build: graphStep },
  Analysis: { title: "obStepAnalysis", build: analysisStep },
  Done: { title: "obStepDone", build: doneStep },
};
/** The step list's groups, a hairline between them. */
const GROUPS: readonly (readonly OnboardingStep[])[] = [["Welcome", "Import"], ["Engine", "Rules"], ["Interface", "Board", "Graph"], ["Analysis"], ["Done"]];

/** The way to open the guide again, as the menus name it. */
export function reopenPath(): string {
  return `${t("Menu.settings")} > ${t("Menu.initSettings")}`;
}

/** The open guide, for the acceptance report. */
let open: { report(): unknown } | null = null;

/** Opens the guide: at start while a first use is in progress (`reopen` false), or from 设置 >
 *  初始化设置 (`reopen` true), there at 引擎 or at `at` (the step its language change restarted
 *  from). */
export function openGuide(reopen: boolean, at?: OnboardingStep): void {
  const view = state.view;
  if (!view || open) return;
  const saved = view.settings.onboarding;
  const first: OnboardingStep = reopen ? at ?? "Engine" : saved.state === "InProgress" ? saved.step : "Welcome";
  let importChoice: OnboardingSource | null = saved.state === "InProgress" ? saved.import : null;
  // The report can be revisited while this window owns it. A restart after commit
  // resumes at Engine or later, without creating a second preview of the same import.
  let imported = !reopen && (importChoice === "Full" || importChoice === "Engines") && STEP_ORDER.indexOf(first) > STEP_ORDER.indexOf("Import");
  const title = t("Menu.initSettings");
  const overlay = el("div", "modal ob-modal");
  const frame = el("section", "auto-setup-window ob-window");
  frame.dataset.key = "guide";
  frame.tabIndex = -1;
  frame.setAttribute("role", "dialog");
  frame.setAttribute("aria-modal", "true");
  frame.setAttribute("aria-label", title);
  const heading = el("header", "modal-title setup-title");
  const close = closeBox(() => void leave(), reopen ? product("close") : product("obSkip"));
  close.dataset.key = "guide.close";
  heading.append(el("h2", "", title), close);
  const layout = el("div", "setup-layout");
  const nav = el("nav", "setup-nav");
  nav.setAttribute("aria-label", product("obSteps"));
  const content = el("div", "ob-content");
  layout.append(nav, content);
  const foot = el("div", "setup-footer");
  const bar = el("div", "ds-footer");
  const start = el("span", "ds-footer-start");
  const end = el("span", "ds-footer-end");
  bar.append(start, end);
  foot.append(bar);
  frame.append(heading, layout, foot);
  overlay.append(frame);

  const pages = new Map<OnboardingStep, Step>();
  let current: OnboardingStep = first;
  /** The furthest step a first use reached: steps before it are ticked, and it and they are free. */
  let reached = STEP_ORDER.indexOf(first);
  let busy = false;
  /** While the 引擎与棋谱文件夹's location changes the page stays: the core takes no progress then. */
  const changing = folderChanging;
  let held = changing();

  const shown = (): OnboardingStep[] => STEP_ORDER.filter((id) => {
    if (id === "Welcome") return !reopen && !imported;
    if (id === "Import") return !reopen && importChoice !== "Fresh" && (!imported || pages.has("Import"));
    return true;
  });
  const ctx: GuideContext = {
    reopen,
    importChoice: () => importChoice,
    setImportChoice(source) {
      if (source === importChoice) return;
      const changed = importChoice !== null;
      importChoice = source;
      pages.get("Import")?.dispose?.();
      pages.delete("Import");
      reached = STEP_ORDER.indexOf("Welcome");
      drawNav();
      if (changed) void save({ state: "InProgress", step: "Welcome", import: source });
    },
    importedRules: () => imported && importChoice === "Full" ? state.view?.java_import.guide?.rules ?? null : false,
    importedTo(target) {
      const markers = state.view?.java_import.guide;
      return !!markers && (target === "WinrateGraph" ? markers.graph : target === "WinrateAlwaysBlack" && markers.perspective);
    },
    markImported() {
      imported = true;
      // The pages after 导入设置 show the imported settings.
      for (const [id, page] of pages) if (STEP_ORDER.indexOf(id) > STEP_ORDER.indexOf("Import")) { page.dispose?.(); pages.delete(id); }
      drawFoot();
    },
    refresh: () => drawFoot(),
    openEngineSettings: (page) => aboveEngineSettings(page),
    openDownloadSource: () => aboveDownloadSource(),
  };
  const page = (id: OnboardingStep): Step => {
    let p = pages.get(id);
    if (!p) { p = PAGES[id].build(ctx); pages.set(id, p); }
    return p;
  };

  function drawNav() {
    // Redrawing replaces the buttons: a focused one hands the focus to the current step's button.
    const hadFocus = nav.contains(document.activeElement);
    nav.replaceChildren();
    const ids = shown();
    let groups = 0;
    for (const group of GROUPS) {
      const members = group.filter((id) => ids.includes(id));
      if (!members.length) continue;
      if (groups++) {
        const sep = el("div", "setup-nav-sep");
        sep.setAttribute("role", "separator");
        nav.append(sep);
      }
      for (const id of members) {
        const k = STEP_ORDER.indexOf(id);
        const b = el("button");
        b.type = "button";
        b.dataset.key = `guide.step.${id}`;
        b.append(wordWrapped(product(PAGES[id].title)));
        const passed = !reopen && k < reached && id !== current;
        if (passed) {
          const tick = icon("check");
          tick.setAttribute("aria-hidden", "true");
          b.append(tick);
          b.setAttribute("aria-description", product("obStepPassed"));
        }
        if (id === current) b.setAttribute("aria-current", "page");
        b.disabled = busy || changing() || (!reopen && k > reached);
        b.onclick = () => void go(id);
        nav.append(b);
      }
    }
    if (hadFocus) nav.querySelector<HTMLElement>('[aria-current="page"]')?.focus();
    fitNav();
  }

  /** WebKit sizes the step list to its names without its scroll bar's room (`scrollbar-gutter`),
   *  which then takes that room from them and breaks a name inside a word. The list gets that room
   *  on top of its own width; `max-width` still holds it in a narrow window, where names wrap whole. */
  function fitNav() {
    nav.style.width = "";
    const gutter = nav.offsetWidth - nav.clientWidth - parseFloat(getComputedStyle(nav).borderRightWidth);
    if (gutter > 0) nav.style.width = `${nav.offsetWidth + gutter}px`;
  }
  // The window's size moves between the wide and the narrow list.
  addEventListener("resize", fitNav);

  const skip = el("button", "", reopen ? product("close") : product("obSkip"));
  skip.type = "button";
  skip.dataset.key = "guide.skip";
  skip.onclick = () => void leave();
  const task = el("span", "ob-task");
  task.setAttribute("role", "status");
  const taskText = el("span", "ob-task-name");
  const taskBar = el("progress");
  const taskBytes = el("span", "ob-task-bytes");
  taskBytes.dataset.key = "guide.task.bytes";
  // The speed and the time left, which may wrap between their words in a narrow window, and the
  // transfer's source, or for a moment the source it switched to, which gives way (ellipsis).
  const taskRate = el("span", "ob-task-rate");
  taskRate.dataset.key = "guide.task.rate";
  const taskSource = el("span", "ob-task-source");
  taskSource.dataset.key = "guide.task.source";
  task.append(taskText, taskBar, taskBytes, taskRate, taskSource);
  const back = el("button", "", product("obBack"));
  back.type = "button";
  back.dataset.key = "guide.back";
  back.onclick = () => {
    const ids = shown();
    const at = ids.indexOf(current);
    if (at > 0) void go(ids[at - 1]);
  };
  const primary = el("button", "primary");
  primary.type = "button";
  primary.dataset.key = "guide.primary";
  primary.onclick = () => void forward();

  function drawTask() {
    const folder = state.view?.folder.task;
    // A download can begin while the old folder is removed.
    const download = changing() ? null : downloadTask();
    const now = folder && !download ? { text: `${product("folderTaskName")} · ${phaseText(folder)}`, bytes: 0, total: null, rate: "", source: "" } : download;
    task.hidden = !now;
    if (!now) return;
    taskText.textContent = now.text;
    taskText.title = now.text;
    taskBytes.textContent = now.total || now.bytes ? byteProgress(now.bytes, now.total) : "";
    taskRate.textContent = now.rate;
    taskRate.hidden = !now.rate;
    if (now.total) { taskBar.max = now.total; taskBar.value = now.bytes; } else taskBar.removeAttribute("value");
    taskSource.textContent = now.source;
    taskSource.title = now.source;
    taskSource.hidden = !now.source;
  }
  function drawFoot() {
    const ids = shown();
    skip.hidden = current === "Done";
    skip.disabled = close.disabled = changing();
    const main = page(current).primary();
    place(start, [...(skip.hidden ? [] : [skip]), ...(main.status ?? []), task]);
    drawTask();
    back.hidden = ids.indexOf(current) <= 0;
    back.disabled = busy || changing();
    // Written only when it changed: drawn on every view, setting the same text would replace the
    // button's text node, and WebKit drops a click whose press landed on a node gone by its release.
    if (primary.textContent !== main.label) primary.textContent = main.label;
    primary.disabled = ((busy || changing()) && !main.stop) || !main.enabled;
    place(end, [...(back.hidden ? [] : [back]), primary]);
    regainFocus();
  }
  /** The control last focused in the guide: a button disabled while the page saves, or a page
   *  drawn again, drops the focus to the document, which then no longer reaches the guide. */
  let lastFocus: HTMLElement | null = null;
  frame.addEventListener("focusin", (e) => { lastFocus = e.target as HTMLElement; });
  const usable = (item: Element | null): item is HTMLElement => item instanceof HTMLElement && item.isConnected && frame.contains(item) && !(item as HTMLButtonElement).disabled && item.getClientRects().length > 0;
  /** The focus fell to the document (or, after the main button, to the guide's frame): back to
   *  `to`, else the control drawn again in place of the one last focused (the same `data-key`),
   *  else the main button. Not while the page saves (the main button is disabled then) nor while
   *  引擎设置 is above the guide. */
  function regainFocus(to: Element | null = lastFocus, fromFrame = false) {
    const now = document.activeElement;
    if (!open || busy || overlay.inert || frame.inert || (now && now !== document.body && !(fromFrame && now === frame))) return;
    const key = lastFocus?.dataset.key;
    const redrawn = key ? frame.querySelector(`[data-key="${CSS.escape(key)}"]`) : null;
    (usable(to) ? to : usable(redrawn) ? redrawn : usable(primary) ? primary : frame).focus();
  }
  // A focused control removed by a redraw (a step list or page drawn again on a new view) leaves
  // the focus on the document, as does WebKit once a pressed control was replaced while the press
  // was handled (its focus then goes nowhere): it comes back once the redraw or the press is done.
  new MutationObserver(() => regainFocus()).observe(frame, { childList: true, subtree: true });
  frame.addEventListener("focusout", (e) => { if (!e.relatedTarget) setTimeout(() => regainFocus(), 0); });

  /** Shows `id`; a first use records it as the step to go on from. */
  async function go(id: OnboardingStep) {
    current = id;
    reached = Math.max(reached, STEP_ORDER.indexOf(id));
    const p = page(id);
    content.replaceChildren(p.element);
    content.scrollTop = 0;
    drawNav();
    drawFoot();
    p.shown?.();
    if (!reopen && !(id === "Import" && imported)) await save({ state: "InProgress", step: id, import: importChoice });
  }
  const save = (onboarding: Onboarding) => run({ type: "SetOnboarding", onboarding });

  /** The main button: the page saves, then the next page shows (完成 ends the guide). */
  async function forward() {
    if (busy) { page(current).primary().stop?.(); return; }
    const pressed = document.activeElement;
    const action = page(current).primary();
    busy = true;
    drawFoot();
    drawNav();
    let next = false;
    try {
      next = await page(current).commit();
    } finally {
      busy = false;
    }
    if (!open) return;
    if (!next) {
      drawNav();
      drawFoot();
      // A nested confirmation closed while the main button was disabled. Return to
      // its opener only if the form still offers the very same action, not a new page.
      if (pressed === primary && page(current).primary() === action) primary.focus();
      else regainFocus(pressed, true);
      return;
    }
    if (current === "Done") {
      if (!reopen) await save({ state: "Completed" });
      end_();
      return;
    }
    const ids = shown();
    await go(ids[ids.indexOf(current) + 1]);
    regainFocus(pressed, true);
  }

  /** 跳过引导 (or the close box, or Escape): a first use asks first, then ends as finished. Reopened,
   *  关闭 ends it at once. Saved pages stay; the shown page's unsaved changes are dropped. */
  async function leave() {
    if (busy || changing()) return;
    if (!reopen) {
      const answer = await options(product("obSkip"), product("obSkipText", reopenPath()), [[product("obSkipConfirm"), "guide.skip.confirm"], [product("obSkipContinue"), "guide.skip.continue"]], 0, "info");
      if (answer !== 0) return;
      await save({ state: "Completed" });
    }
    end_();
  }

  // Lend the guide's layer, not the workbench. A nested confirmation can then
  // restore the layer without also enabling the waiting guide or the menus.
  async function above(shown: () => Promise<void>) {
    const opener = lastFocus;
    frame.inert = true;
    try {
      await shown();
    } finally {
      if (open) {
        if (state.view) page(current).update?.(state.view);
        drawFoot();
        frame.inert = false;
        regainFocus(opener);
      }
    }
  }
  const aboveEngineSettings = (pageName?: Parameters<typeof openEngineWindow>[0]) => above(async () => {
    // The tool mounts synchronously, before its resource inspection finishes.
    const ready = openEngineWindow(pageName);
    const tool = document.querySelector<HTMLElement>('[data-key="auto-setup"]')!;
    overlay.append(tool);
    tool.inert = false; // An existing window was under the guide.
    tool.addEventListener("keydown", (e) => trapTab(e, tool));
    tool.focus();
    const { promise, resolve } = Promise.withResolvers<void>();
    const watch = new MutationObserver(() => { if (!tool.isConnected) { watch.disconnect(); resolve(); } });
    watch.observe(overlay, { childList: true });
    await Promise.all([ready, promise]);
  });
  // A download no address delivered: 综合设置 (a modal dialog) at 下载源, until it is closed.
  const aboveDownloadSource = () => above(async () => {
    await openSettingsAt("config.download.source", overlay);
    if (!dialogOpen(overlay)) return;
    const { promise, resolve } = Promise.withResolvers<void>();
    const watch = new MutationObserver(() => { if (!dialogOpen(overlay)) { watch.disconnect(); resolve(); } });
    watch.observe(document.getElementById("dialog")!, { childList: true, subtree: true });
    await promise;
  });

  const unsubscribeView = registerViewHandler((v) => {
    for (const p of pages.values()) p.update?.(v);
    if (held !== changing()) {
      held = !held;
      drawNav();
    }
    drawFoot();
  });
  const unsubscribeDownload = onDownloadChange(() => {
    pages.get("Engine")?.update?.(state.view!);
    pages.get("Done")?.update?.(state.view!);
    drawFoot();
  });
  const previous = document.activeElement as HTMLElement | null;
  function end_() {
    for (const p of pages.values()) p.dispose?.();
    unsubscribeView();
    unsubscribeDownload();
    removeEventListener("resize", fitNav);
    closeLayer();
    overlay.remove();
    open = null;
    previous?.focus?.();
  }

  frame.addEventListener("keydown", (e) => {
    e.stopPropagation();
    if (e.isComposing || e.keyCode === 229) return;
    if (e.key === "Escape") { e.preventDefault(); void leave(); return; }
    // Enter is the main button (DESIGN.md), once a press, except on a control with its own Enter.
    if (e.key === "Enter" && !e.altKey && !e.ctrlKey && !e.metaKey && !e.shiftKey) {
      const at = e.target as HTMLElement;
      if (at instanceof HTMLButtonElement || at instanceof HTMLTextAreaElement || at.tagName === "SUMMARY") return;
      e.preventDefault();
      if (e.repeat || primary.disabled) return;
      // A field that takes its value on `change` (a path, the shadow size) gets it first, as it
      // would on leaving the field: the browser fires `change` on blur, which the prevented Enter
      // and the page change after it never do. The focus stays on the field.
      if (at instanceof HTMLInputElement) {
        at.blur();
        at.focus({ preventScroll: true });
      }
      primary.click();
      return;
    }
    if (isTab(e)) {
      const items = focusables(frame).filter((item) => item !== close);
      const at = items.indexOf(document.activeElement as HTMLElement);
      e.preventDefault();
      const nextItem = at < 0 ? items.at(e.shiftKey ? -1 : 0) : items[(at + (e.shiftKey ? -1 : 1) + items.length) % items.length];
      nextItem?.focus({ focusVisible: true } as FocusOptions);
    }
  });
  frame.addEventListener("pointerdown", (e) => e.stopPropagation());

  open = {
    report: () => ({
      reopen,
      step: current,
      steps: [...nav.querySelectorAll<HTMLButtonElement>("button")].map((b) => ({ key: b.dataset.key, text: b.textContent, current: b.getAttribute("aria-current") === "page", passed: !!b.querySelector(".icon"), disabled: b.disabled })),
      primary: { text: primary.textContent, disabled: primary.disabled },
      back: !back.hidden,
      skip: skip.hidden ? null : skip.textContent,
      task: task.hidden ? null : { text: taskText.textContent, bytes: taskBytes.textContent, rate: taskRate.textContent, source: taskSource.textContent },
      box: frame.getBoundingClientRect().toJSON(),
      footerTop: foot.getBoundingClientRect().top,
      // What the guide cuts short: an element whose content is wider than its box, or an option
      // wider than its list's field.
      cut: cutTexts(frame),
      page: content.textContent,
      // What assistive technology reads beside the text: names, descriptions, tooltips, and the
      // fields' error reasons (aria-describedby / aria-errormessage targets are in `page`).
      names: [...frame.querySelectorAll<HTMLElement>("[aria-label], [aria-description], [title]")]
        .map((node) => [node.getAttribute("aria-label"), node.getAttribute("aria-description"), node.title].filter(Boolean).join(" | ")),
      invalid: [...frame.querySelectorAll<HTMLElement>("[aria-invalid='true']")].map((node) => ({
        key: node.dataset.key ?? node.querySelector<HTMLElement>("[data-key]")?.dataset.key ?? null,
        reason: (node.getAttribute("aria-errormessage") && document.getElementById(node.getAttribute("aria-errormessage")!)?.textContent) || null,
      })),
      // The pictures the 其他图片… tiles show (the user's own while chosen).
      pictures: [...frame.querySelectorAll<HTMLImageElement>("button.appearance-tile img")].map((img) => img.src),
      scrolls: content.scrollHeight > content.clientHeight + 1,
      // The page wider than its area (a horizontal scroll bar): the elements reaching past it.
      wide: content.scrollWidth > content.clientWidth + 1 ? widerThan(content) : [],
      // A step name broken inside a word (between two letters or two CJK characters).
      navBroken: brokenNames(nav),
      nav: { width: nav.offsetWidth, client: nav.clientWidth, scroll: nav.scrollWidth, names: [...nav.querySelectorAll<HTMLElement>(".ob-nav-name")].map((n) => [n.textContent, Math.round(n.getBoundingClientRect().width), Math.round(n.getBoundingClientRect().height)]) },
    }),
  };
  const closeLayer = openModalLayer(overlay);
  void go(first);
  // The first control of the page takes the focus (a page without any: the main button).
  (focusables(content)[0] ?? (primary.disabled ? frame : primary)).focus();
}

/** The controls Tab stops at inside `root`, in order: the shown, enabled ones; of a radio group
 *  only its checked radio (or its first, none being checked). */
function focusables(root: HTMLElement): HTMLElement[] {
  return [...root.querySelectorAll<HTMLElement>("button:not(:disabled), input:not(:disabled), select:not(:disabled), textarea:not(:disabled), summary, [tabindex='0']")]
    .filter((item) => item.getClientRects().length > 0)
    .filter((item, _, all) => {
      if (!(item instanceof HTMLInputElement) || item.type !== "radio" || item.checked) return true;
      const group = all.filter((o): o is HTMLInputElement => o instanceof HTMLInputElement && o.type === "radio" && o.name === item.name);
      return !group.some((o) => o.checked) && group[0] === item;
    });
}

/** Puts `nodes` into `host` unless it holds them already in that order; moving a node would take
 *  its focus away, so a moved focused node gets it back. */
function place(host: HTMLElement, nodes: HTMLElement[]): void {
  if (nodes.length === host.children.length && nodes.every((node, k) => host.children[k] === node)) return;
  const focused = document.activeElement;
  host.replaceChildren(...nodes);
  if (focused instanceof HTMLElement && focused !== document.activeElement && focused.isConnected) focused.focus();
}

/** The elements inside `area` whose right edge passes its own, outermost first. */
function widerThan(area: HTMLElement): string[] {
  const right = area.getBoundingClientRect().left + area.clientWidth;
  return [...area.querySelectorAll<HTMLElement>("*")]
    .filter((node) => node.getClientRects().length > 0 && node.getBoundingClientRect().right > right + 1)
    .slice(0, 6)
    .map((node) => `${node.tagName.toLowerCase()}.${[...node.classList].join(".")} ${Math.round(node.getBoundingClientRect().right - right)}px: ${(node.textContent ?? "").slice(0, 40)}`);
}

/** A step's name whose lines may break only between its words: one text node a word, a `<wbr>`
 *  between them, and (onboarding.css) no break between two CJK characters of a word. Chinese and
 *  Japanese have no spaces, so without this a narrow step list breaks 設定のインポート or 棋盘与棋子
 *  inside a word. ICU splits a katakana loanword into its dictionary's parts (イン|ポート), so a run
 *  of katakana stays one word. */
function wordWrapped(name: string): HTMLElement {
  const span = el("span", "ob-nav-name");
  const segments = new Intl.Segmenter(document.documentElement.lang || undefined, { granularity: "word" });
  const words: string[] = [];
  for (const { segment } of segments.segment(name)) {
    const last = words.length - 1;
    if (last >= 0 && KATAKANA.test(words[last]) && KATAKANA.test(segment)) words[last] += segment;
    else words.push(segment);
  }
  words.forEach((word, k) => {
    if (k > 0) span.append(document.createElement("wbr"));
    span.append(word);
  });
  return span;
}

/** Katakana with its long-vowel mark ー (which Unicode counts as common to both kana). */
const KATAKANA = /^[\p{Script=Katakana}ー]+$/u;

/** The step names broken inside a word: a line that starts other than at the start of one of the
 *  name's words (`wordWrapped`), which happens only when a word alone is wider than the list. */
function brokenNames(nav: HTMLElement): string[] {
  const broken: string[] = [];
  const graphemes = new Intl.Segmenter(undefined, { granularity: "grapheme" });
  const range = document.createRange();
  for (const name of nav.querySelectorAll<HTMLElement>(".ob-nav-name")) {
    if (name.getClientRects().length === 0) continue;
    let line: number | null = null;
    names: for (const word of name.childNodes) {
      if (!(word instanceof Text)) continue;
      for (const { index, segment } of graphemes.segment(word.data)) {
        range.setStart(word, index);
        range.setEnd(word, index + segment.length);
        // A character at a line break may also report an empty box at the end of the line before.
        const rect = [...range.getClientRects()].filter((r) => r.width > 0).at(-1);
        if (!rect || /\s/.test(segment)) continue;
        const middle = rect.top + rect.height / 2;
        const newLine = line !== null && middle > line + rect.height / 2;
        if (newLine && index > 0) { broken.push(name.textContent ?? ""); break names; }
        if (line === null || newLine) line = middle;
      }
    }
  }
  return broken;
}

/** The texts the guide shows cut: a box narrower than its content (a select's option wider than
 *  the field; its padding holds the chevron). */
function cutTexts(root: HTMLElement): string[] {
  const measure = document.createElement("canvas").getContext("2d")!;
  const cut: string[] = [];
  for (const node of root.querySelectorAll<HTMLElement>("*")) {
    if (node.getClientRects().length === 0) continue;
    const style = getComputedStyle(node);
    if (node instanceof HTMLSelectElement) {
      measure.font = style.font;
      const room = node.clientWidth - parseFloat(style.paddingLeft) - parseFloat(style.paddingRight);
      for (const option of node.options) if (measure.measureText(option.text).width > room + 0.5) cut.push(option.text);
    } else if (style.display !== "inline" && !(node instanceof HTMLCanvasElement) && style.overflowX !== "auto" && style.overflowY !== "auto" && node.scrollWidth > node.clientWidth + 1) cut.push((node.textContent ?? "").slice(0, 80));
  }
  return cut;
}

/** The open guide as drawn, for the acceptance probe; null while closed. */
export function guideReport(): unknown {
  return open?.report() ?? null;
}

Object.assign(COMMANDS, {
  "menu.initSettings": { run: () => openGuide(true) },
});
