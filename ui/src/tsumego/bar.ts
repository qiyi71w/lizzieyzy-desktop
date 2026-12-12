// 死活分析's control bar: between the workbench and the bottom toolbar while a session runs, in
// the AI 陪练 bar's grammar (the bars' ground, controls as segments of capsules), so the board
// itself is never covered. The first line holds the session: its name, 编题 / 分析, the attacker
// 自动检测 resolved and the 围墙贴目, the notes, then 返回原谱 / 保留到主棋盘 and 另存为 SGF /
// 仅导出原题面. 参数 opens a second line with the 死活围墙 options (先手方, 进攻方, 添加劫材, 墙面间距,
// 仅限框内搜索) and, in 编题态, 围墙预览 and the problem tools (清空题面, 位置, the shifts, 屏幕抓取,
// where other problem sources join). Every control is a native button or field in the Tab order;
// a click leaves the keyboard where it was. Rust owns the session; this bar sends `Tsumego`
// commands and shows `WorkbenchView.tsumego`.
import { run, saveRecordAs, saveStamp, state } from "../app";
import type { CommandResult, Stone, TsumegoAnchor, TsumegoCommand, TsumegoFrameSettings, TsumegoSessionView } from "../contract/generated";
import { confirm } from "../dialogs";
import { icon, type IconName } from "../design/icons";
import { stepper } from "../design/stepper";
import { choosePlacement } from "../editing/commands";
import { product, t } from "../i18n";
import { confirmDiscardProblem } from "./confirm";
import { openCaptureFrame } from "./dialogs";
import { autoAttacker, frameKomi, sessionNotes } from "./model";
import { frameFailureMessage, validateWallDistance, type ProductMessage } from "./validation";
import "./text";
import "./bar.css";

/** Notes that guide rather than warn. */
const GUIDES: Record<string, true> = { tsumegoEmptyProblem: true, tsumegoVariationsReset: true };

const ui = {
  /** 围墙预览: the frame drawn over 原题面 in 编题态. */
  preview: true,
  /** 参数 open or closed by the user; null follows the window (open from 900×600). */
  options: null as boolean | null,
  /** What the last action of the bar said (a rebuilt frame, a refused setting) until the next. */
  note: null as ProductMessage | null,
};

let host: HTMLElement | null = null;
let paint: ((s: TsumegoSessionView) => void) | null = null;
let focusFirst: (() => void) | null = null;
let clearWall: (() => void) | null = null;
let layoutChanged = () => {};

/** 墙面间距 as the field shows it: `null` when it shows the distance in use, a new distance, or why
 *  the typed text is no distance. */
type WallDraft = { ok: true; value: number | null } | { ok: false; note: ProductMessage };
let readWall: () => WallDraft = () => ({ ok: true, value: null });

/** Whether the frame preview is drawn (main.ts paints it). */
export function tsumegoPreviewShown(): boolean {
  return ui.preview;
}

function send(op: TsumegoCommand): Promise<CommandResult | null> {
  return run({ type: "Tsumego", op });
}

function repaint(): void {
  const s = state.view?.tsumego;
  if (s) paint?.(s);
}

/** A capsule segment: a native button, which a click does not focus. */
function segment(key: string, text: string, act: () => void, title = ""): HTMLButtonElement {
  const b = document.createElement("button");
  b.type = "button";
  b.className = "tb-pill";
  b.dataset.key = key;
  b.textContent = text;
  if (title) b.title = title;
  b.addEventListener("mousedown", (e) => e.preventDefault());
  b.addEventListener("click", act);
  return b;
}

function iconSegment(key: string, name: IconName, label: string, act: () => void): HTMLButtonElement {
  const b = segment(key, "", act, label);
  b.className = "tb-icon";
  b.setAttribute("aria-label", label);
  b.append(icon(name));
  return b;
}

function capsule(name: string, label: string, ...items: HTMLElement[]): HTMLElement {
  const cap = document.createElement("span");
  cap.className = "tb-cap";
  cap.dataset.name = name;
  if (label) {
    cap.setAttribute("role", "group");
    cap.setAttribute("aria-label", label);
  }
  cap.append(...items);
  return cap;
}

function caption(text: string): HTMLElement {
  const group = document.createElement("span");
  group.className = "tb-group";
  const label = document.createElement("span");
  label.className = "tb-label";
  label.textContent = text;
  group.append(label);
  return group;
}

function setText(e: HTMLElement, text: string): void {
  if (e.textContent !== text) e.textContent = text;
}

function setOn(b: HTMLButtonElement, on: boolean): void {
  b.classList.toggle("on", on);
  b.setAttribute("aria-pressed", String(on));
}

/** A 死活围墙 option as a capsule: its Java name, then one segment per choice. */
function choices<T extends string>(key: string, label: string, options: [T, string][], pick: (value: T) => void) {
  const buttons = options.map(([value, text]) => segment(`${key}.${value}`, text, () => pick(value)));
  return {
    el: capsule(key, label, caption(label), ...buttons),
    set: (value: T) => buttons.forEach((b, k) => setOn(b, options[k][0] === value)),
  };
}

/** The settings the core answered for, with `patch` over them; the reply shows in the notes. A
 *  墙面间距 typed but not yet entered goes with them, or stops them when it is out of range. */
async function setFrame(patch: Partial<TsumegoFrameSettings>): Promise<void> {
  const s = state.view?.tsumego;
  if (!s) return;
  const wall = readWall();
  if (!wall.ok) {
    ui.note = wall.note;
    repaint();
    return;
  }
  ui.note = null;
  const typed = wall.value === null ? {} : { wallDistance: wall.value };
  const r = await send({ op: "SetFrameSettings", settings: { ...s.frame, ...typed, ...patch } });
  if (r?.type === "TsumegoFrameApplied") ui.note = r.variations_reset ? { key: "tsumegoVariationsReset", args: [] } : null;
  else if (r?.type === "TsumegoNotFramed") ui.note = frameFailureMessage(r.reason);
  repaint();
}

/** 分析 (or Enter in 编题态): the frame is built from 原题面 and the engine analyses it; moves
 *  alternate again, as after Java's 确定. A 墙面间距 still being typed is taken first; out of
 *  range, it is marked and nothing starts. */
export async function startTsumegoAnalysis(): Promise<void> {
  const wall = readWall();
  if (!wall.ok) {
    ui.note = wall.note;
    repaint();
    return;
  }
  if (wall.value !== null) await setFrame({ wallDistance: wall.value });
  ui.note = null;
  const r = await send({ op: "StartAnalysis" });
  if (r?.type === "TsumegoFrameApplied") choosePlacement("alternate", false);
  else if (r?.type === "TsumegoNotFramed") ui.note = frameFailureMessage(r.reason);
  repaint();
}

async function backToRecord(): Promise<void> {
  const r = await send({ op: "Exit", discard: null });
  if (r?.type === "TsumegoNeedsDiscardConfirmation" && (await confirmDiscardProblem("back"))) await send({ op: "Exit", discard: r.problem });
}

async function exportProblem(): Promise<void> {
  const r = await send({ op: "ExportProblemSgf", suggested_name: `${product("tsumegoProblemFile")}_${saveStamp()}` });
  if (r?.type === "NeedsTsumegoProblemOverwriteConfirmation" && (await confirm(t("LizzieFrame.warning"), t("LizzieFrame.prompt.sgfExists")))) {
    await send({ op: "ExportProblemSgfTo", path: r.path });
  }
}

const optionsOpen = () => ui.options ?? (window.innerWidth >= 900 && window.innerHeight >= 600);

/** Builds the bar before the bottom toolbar, hidden until a session runs; `onLayout` lays the
 *  workbench out again when the bar's height changes. */
export function bindTsumegoBar(onLayout: () => void): void {
  layoutChanged = onLayout;
  const bar = document.createElement("div");
  bar.className = "ts-bar";
  bar.dataset.name = "tsumegoBar";
  bar.setAttribute("role", "group");
  bar.setAttribute("aria-label", product("tsumegoBar"));
  bar.hidden = true;
  // Enter and Space press the focused button, once per press, and go no further (Space would
  // toggle the analysis, Enter start it).
  bar.addEventListener("keydown", (e) => {
    const b = e.target;
    if (!(b instanceof HTMLButtonElement) || (e.key !== "Enter" && e.key !== " ") || e.altKey || e.ctrlKey || e.metaKey || e.shiftKey) return;
    e.stopPropagation();
    e.preventDefault();
    if (!e.repeat && !b.disabled) b.click();
  });

  // ---- the session line
  const title = document.createElement("span");
  title.className = "ts-title";
  title.textContent = product("tsumegoBar");
  const editPhase = segment("tsumego.phase.edit", product("tsumegoPhaseEdit"), () => {
    ui.note = null;
    void send({ op: "SwitchToEditing" });
  });
  const analyzePhase = segment("tsumego.phase.analyze", product("tsumegoPhaseAnalyze"), () => void startTsumegoAnalysis());
  const badge = document.createElement("span");
  badge.className = "ts-badge";
  badge.dataset.name = "tsumego.attacker";
  const komi = document.createElement("span");
  komi.className = "ts-komi";
  komi.dataset.name = "tsumego.komi";
  const options = segment("tsumego.options", product("tsumegoParameters"), () => {
    ui.options = !optionsOpen();
    repaint();
  });
  options.append(icon("chevron-down"));
  options.setAttribute("aria-controls", "tsumegoOptions");
  const notes = document.createElement("span");
  notes.className = "ts-notes";
  notes.dataset.name = "tsumego.notes";
  notes.setAttribute("role", "status");
  notes.setAttribute("aria-live", "polite");
  const leave = capsule(
    "tsumego.leave", "",
    segment("tsumego.back", product("tsumegoBack"), () => void backToRecord()),
    segment("tsumego.keep", product("tsumegoKeep"), () => void send({ op: "KeepOnMainBoard" })),
  );
  const save = capsule(
    "tsumego.save", "",
    segment("tsumego.saveAs", product("tsumegoSaveAs"), () => void saveRecordAs()),
    segment("tsumego.exportProblem", product("tsumegoExportProblem"), () => void exportProblem(), product("tsumegoExportProblemTip")),
  );
  const actions = document.createElement("span");
  actions.className = "ts-actions";
  actions.append(leave, save);
  const main = document.createElement("div");
  main.className = "ts-row";
  // A working-mode switch (死活围墙 / 局部研究) goes between the title and 编题｜分析; a mode's own
  // controls take the place of the second line.
  main.append(title, capsule("tsumego.phase", "", editPhase, analyzePhase), badge, komi, capsule("tsumego.optionsToggle", "", options), notes, actions);

  // ---- 参数: the 死活围墙 options, then the problem tools of 编题态
  const toPlay = choices("tsumego.toPlay", t("TsumeGoFrame.lblToPlay"), [
    ["Keep", t("TsumeGoFrame.rdoKeepOn")],
    ["Black", t("TsumeGoFrame.rdoBlackToPlay")],
    ["White", t("TsumeGoFrame.rdoWhiteToPlay")],
  ], (toPlay) => void setFrame({ toPlay }));
  const attacker = choices("tsumego.attacker", t("TsumeGoFrame.lblAttacker"), [
    ["Auto", t("TsumeGoFrame.rdoAutoDetect")],
    ["Black", t("TsumeGoFrame.rdoBlackAttack")],
    ["White", t("TsumeGoFrame.rdoWhiteAttack")],
  ], (attacker) => void setFrame({ attacker }));
  const koThreat = choices("tsumego.ko", t("TsumeGoFrame.lblKoThreat"), [
    ["Both", t("TsumeGoFrame.rdoKoBoth")],
    ["Attacker", t("TsumeGoFrame.rdoKoAttacker")],
    ["Defender", t("TsumeGoFrame.rdoKoDefender")],
    ["None", t("TsumeGoFrame.rdoKoNone")],
  ], (koThreat) => void setFrame({ koThreat }));
  const wallName = t("TsumeGoFrame.lblWallDistance");
  const wall = document.createElement("input");
  wall.type = "text";
  wall.inputMode = "numeric";
  wall.className = "tb-input";
  wall.dataset.key = "tsumego.wall";
  wall.setAttribute("aria-label", wallName);
  wall.step = "1";
  /** 墙面间距 as typed: a whole number in range, else marked with the reason and kept as typed
   *  until changed (the saved distance stays). */
  readWall = () => {
    const s = state.view?.tsumego;
    if (!s) return { ok: true, value: null };
    const checked = validateWallDistance(wall.value, s.board_size);
    wall.classList.toggle("invalid", !checked.ok);
    wall.setAttribute("aria-invalid", String(!checked.ok));
    if (!checked.ok) return { ok: false, note: frameFailureMessage(checked.failure) };
    return { ok: true, value: checked.value === s.frame.wallDistance ? null : checked.value };
  };
  const applyWall = () => {
    const checked = readWall();
    if (checked.ok && checked.value !== null) {
      void setFrame({ wallDistance: checked.value });
      return;
    }
    ui.note = checked.ok ? null : checked.note;
    repaint();
  };
  wall.addEventListener("change", applyWall);
  wall.addEventListener("keydown", (e) => {
    if (e.key !== "Enter" || e.isComposing) return;
    e.preventDefault();
    applyWall();
  });
  const wallGroup = caption(wallName);
  wallGroup.append(stepper(wall));
  const boxOnly = segment("tsumego.boxOnly", product("tsumegoBoxOnly"), () => void setFrame({ allowBoxOnly: !state.view?.tsumego?.frame.allowBoxOnly }), product("tsumegoBoxOnlyTip"));
  const preview = segment("tsumego.preview", product("tsumegoPreview"), () => {
    ui.preview = !ui.preview;
    repaint();
    layoutChanged();
  }, product("tsumegoPreviewTip"));
  const frameOptions = document.createElement("span");
  frameOptions.className = "ts-group";
  frameOptions.append(toPlay.el, attacker.el, koThreat.el, capsule("tsumego.wallDistance", wallName, wallGroup), capsule("tsumego.toggles", "", boxOnly, preview));

  const clear = segment("tsumego.clear", product("tsumegoClearProblem"), () => void send({ op: "ClearProblem" }));
  clear.classList.add("danger");
  const anchors: [TsumegoAnchor, string][] = [
    ["TopLeft", "tsumegoTopLeft"],
    ["TopRight", "tsumegoTopRight"],
    ["BottomLeft", "tsumegoBottomLeft"],
    ["BottomRight", "tsumegoBottomRight"],
    ["Center", "tsumegoCenter"],
  ];
  const position = product("tsumegoPosition");
  const align = capsule("tsumego.align", position, caption(position),
    ...anchors.map(([anchor, key]) => segment(`tsumego.align.${anchor}`, product(key), () => void send({ op: "AlignProblem", anchor }))));
  const shifts: [string, IconName, string, number, number][] = [
    ["left", "chevron-left", "tsumegoShiftLeft", -1, 0],
    ["up", "chevron-up", "tsumegoShiftUp", 0, -1],
    ["down", "chevron-down", "tsumegoShiftDown", 0, 1],
    ["right", "chevron-right", "tsumegoShiftRight", 1, 0],
  ];
  const shift = capsule("tsumego.shift", "", ...shifts.map(([name, glyph, key, dx, dy]) =>
    iconSegment(`tsumego.shift.${name}`, glyph, product(key), () => void send({ op: "NudgeProblem", dx, dy }))));
  // Where problems come from; later sources (pasted or opened pictures) join 屏幕抓取 here.
  const sources = capsule("tsumego.sources", "", segment("tsumego.capture", t("TsumeGoFrame.btnCapture"), openCaptureFrame));
  // 原题面's own side to play (what 先手方 继承 takes, and what 仅导出原题面 and 保留到主棋盘 keep).
  const problemSide = choices("tsumego.problemToPlay", product("tsumegoProblemToPlay"), [
    ["Black", t("TsumeGoFrame.rdoBlackToPlay")],
    ["White", t("TsumeGoFrame.rdoWhiteToPlay")],
  ], (color: Stone) => void send({ op: "SetProblemToPlay", color }));
  const problemTools = document.createElement("span");
  problemTools.className = "ts-group";
  problemTools.append(problemSide.el, capsule("tsumego.clearCap", "", clear), align, shift, sources);

  const second = document.createElement("div");
  second.className = "ts-row";
  second.id = "tsumegoOptions";
  second.append(frameOptions, problemTools);
  bar.append(main, second);
  document.getElementById("bottombar")!.before(bar);
  host = bar;
  new ResizeObserver(() => layoutChanged()).observe(bar);
  // 参数 left to the window opens and closes with it.
  window.addEventListener("resize", () => {
    if (ui.options === null && !bar.hidden) repaint();
  });

  let notesShown = "";
  paint = (s) => {
    const editing = s.phase === "Editing";
    setOn(editPhase, editing);
    setOn(analyzePhase, !editing);
    analyzePhase.title = editing ? product("tsumegoStartAnalysisTip") : "";
    const resolved: Stone | null = autoAttacker(s);
    setText(badge, resolved ? product(resolved === "Black" ? "tsumegoAutoBlack" : "tsumegoAutoWhite") : "");
    badge.hidden = !resolved;
    const k = frameKomi(s);
    setText(komi, k === null ? "" : product("tsumegoFrameKomi", String(k)));
    komi.hidden = k === null;
    const open = optionsOpen();
    setOn(options, open);
    options.setAttribute("aria-expanded", String(open));
    second.hidden = !open;
    toPlay.set(s.frame.toPlay);
    problemSide.set(s.problem_to_play);
    attacker.set(s.frame.attacker);
    koThreat.set(s.frame.koThreat);
    wall.min = String(s.wall_distance_min);
    wall.max = String(s.wall_distance_max);
    if (document.activeElement !== wall && !wall.classList.contains("invalid")) wall.value = String(s.frame.wallDistance);
    setOn(boxOnly, s.frame.allowBoxOnly);
    setOn(preview, ui.preview);
    preview.hidden = !editing;
    problemTools.hidden = !editing;
    const shown = sessionNotes(s);
    if (ui.note && !shown.some((n) => n.key === ui.note!.key)) shown.push(ui.note);
    const text = JSON.stringify(shown);
    if (text !== notesShown) {
      notesShown = text;
      notes.replaceChildren(...shown.map((n) => {
        const line = document.createElement("span");
        line.className = GUIDES[n.key] ? "ts-note" : "ts-note warning";
        line.textContent = product(n.key, ...n.args);
        return line;
      }));
    }
  };
  focusFirst = () => (state.view?.tsumego?.phase === "Editing" ? analyzePhase : editPhase).focus();
  clearWall = () => {
    wall.classList.remove("invalid");
    wall.removeAttribute("aria-invalid");
  };
}

let shownPhase: string | null = null;

/** Shows, updates or hides the bar for the latest view. A session starting takes the keyboard to
 *  the bar (Enter then starts the analysis); a session ending forgets the bar's notes. */
export function refreshTsumegoBar(s: TsumegoSessionView | null): void {
  if (!host) return;
  const was = shownPhase;
  shownPhase = s?.phase ?? null;
  if (was !== shownPhase) ui.note = null;
  host.hidden = !s;
  if (!s) return;
  // A new session starts from its saved 墙面间距, not a refused one typed in the last.
  if (was === null) clearWall?.();
  paint?.(s);
  if (was === null) focusFirst?.();
}

/** Shift+E while a session runs: the keyboard goes to the bar. */
export function focusTsumegoBar(): void {
  focusFirst?.();
}

/** What the acceptance channel reports of the bar: its box, the notes, the control holding the
 *  keyboard, and each control with whether Tab reaches it and whether its label is cut. */
export function tsumegoBarReport() {
  if (!host || host.hidden) return null;
  const box = (e: Element) => {
    const r = e.getBoundingClientRect();
    return { x: Math.round(r.left), y: Math.round(r.top), w: Math.round(r.width), h: Math.round(r.height) };
  };
  return {
    rect: box(host),
    preview: ui.preview,
    optionsOpen: optionsOpen(),
    badge: host.querySelector<HTMLElement>(".ts-badge:not([hidden])")?.textContent ?? null,
    komi: host.querySelector<HTMLElement>(".ts-komi:not([hidden])")?.textContent ?? null,
    notes: [...host.querySelectorAll<HTMLElement>(".ts-note")].map((n) => ({ text: n.textContent ?? "", warning: n.classList.contains("warning") })),
    focused: host.contains(document.activeElement) ? (document.activeElement as HTMLElement).dataset.key ?? null : null,
    controls: [...host.querySelectorAll<HTMLElement>("button, input")]
      .filter((c) => c.getClientRects().length > 0)
      .map((c) => ({
        key: c.dataset.key ?? "",
        tabbable: c.tabIndex >= 0 && !(c as HTMLButtonElement | HTMLInputElement).disabled,
        pressed: c.getAttribute("aria-pressed"),
        overflows: c.scrollWidth > c.clientWidth + 1,
        box: box(c),
      })),
  };
}
