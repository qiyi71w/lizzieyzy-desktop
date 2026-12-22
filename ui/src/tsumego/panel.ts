// Session commands and controls share a single projection; moving the panel never rebuilds them.
import { run, saveRecordAs, saveStamp, shownRecord, state } from "../app";
import type { ProofBranch, ProofStep } from "../contract/generated";
import type { CommandResult, Point, Stone, TsumegoAnchor, TsumegoCommand, TsumegoFrameSettings, TsumegoMode, TsumegoProofStatus, TsumegoSessionView, TsumegoTargetView } from "../contract/generated";
import { setStudyTool, studyToolLit } from "../analysis/region";
import { confirm, options as optionDialog } from "../dialogs";
import { icon, type IconName } from "../design/icons";
import { stepper } from "../design/stepper";
import { choosePlacement } from "../editing/commands";
import { product, t } from "../i18n";
import { coordinateLabels } from "../workbench/paint";
import { confirmDiscardProblem } from "./confirm";
import { openCaptureFrame } from "./dialogs";
import { openProblemPicture, pasteProblemPicture } from "./pictures";
import { autoAttacker, balanceRefusal, frameKomi, MAX_STUDY_DEPTH, MAX_STUDY_KOMI, MIN_STUDY_DEPTH, noteOutlived, readStudyDepth, readStudyKomi, sessionNotes, STUDY_DEPTHS, studyKomiBadge, unframedTrial } from "./model";
import { readingActionKey } from "./reading";
import { readingBlock } from "./readingPanel";
import { frameFailureMessage, validateWallDistance, type ProductMessage } from "./validation";
import "./text";
import { currentToolConfirmation, floatingPanel } from "./floating";
import "./panel.css";

/** Notes that guide rather than warn. */
const GUIDES: Record<string, true> = { tsumegoNoLocal: true, tsumegoOutsideKo: true, tsumegoEmptyProblem: true, tsumegoVariationsReset: true, tsumegoStudyHint: true, tsumegoStudyRestarted: true };

const PROOF_STATUS: Record<TsumegoProofStatus, string> = {
  Running: "tsumegoProofRunning",
  Alive: "tsumegoProofAlive",
  Dead: "tsumegoProofDead",
  Seki: "tsumegoProofSeki",
  Nodes: "tsumegoProofNodes",
  Depth: "tsumegoProofDepth",
  Boundary: "tsumegoProofBoundary",
  History: "tsumegoProofHistory",
  Rules: "tsumegoProofRules",
  Unsettled: "tsumegoProofUnsettled",
  Stopped: "tsumegoProofStopped",
  Failed: "tsumegoProofFailed",
};

const PROOF_LIMITS = [10_000, 100_000, 1_000_000] as const;
const DEFAULT_PROOF_LIMIT = 1_000_000;
const PROOF_DEPTH: Record<number, number> = { 10_000: 16, 100_000: 24, 1_000_000: 32 };
type ProofLimit = typeof PROOF_LIMITS[number];

const ui = {
  /** 围墙预览: the frame drawn over 原题面 in 编题态. */
  preview: true,
  /** 参数 open or closed by the user; null follows the window (open from 900×600). */
  options: null as boolean | null,
  /** What the last action of the panel said (a rebuilt frame, a refused setting) until the next. */
  note: null as ProductMessage | null,
};

let host: HTMLElement | null = null;
let paint: ((s: TsumegoSessionView) => void) | null = null;
let firstKey = "";
let clearFields: (() => void) | null = null;
let layoutChanged = () => {};
let floating: ReturnType<typeof floatingPanel> | null = null;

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
function segment(key: string, text: string, act?: () => void, title = ""): HTMLButtonElement {
  const b = document.createElement("button");
  b.type = "button";
  b.className = "tb-pill";
  b.dataset.key = key;
  b.textContent = text;
  if (title) b.title = title;
  b.addEventListener("mousedown", (e) => e.preventDefault());
  if (act) b.addEventListener("click", act);
  return b;
}

function iconSegment(key: string, name: IconName, label: string, act?: () => void): HTMLButtonElement {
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

/** Greyed but still a Tab stop (DESIGN.md: unavailable buttons are aria-disabled). */
function greyed(b: HTMLButtonElement, off: boolean): void {
  b.classList.toggle("disabled", off);
  b.setAttribute("aria-disabled", String(off));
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
 *  墙面间距 typed but not yet entered goes with them, or stops them when it is out of range.
 *  Whether the core took them: false when they were refused or could not be saved. */
async function setFrame(patch: Partial<TsumegoFrameSettings>): Promise<boolean> {
  const s = state.view?.tsumego;
  if (!s || unframedTrial(s)) return false;
  const wall = readWall();
  if (!wall.ok) {
    ui.note = wall.note;
    repaint();
    return false;
  }
  ui.note = null;
  const typed = wall.value === null ? {} : { wallDistance: wall.value };
  const r = await send({ op: "SetFrameSettings", settings: { ...s.frame, ...typed, ...patch } });
  if (r?.type === "TsumegoFrameApplied") ui.note = r.variations_reset ? { key: "tsumegoVariationsReset", args: [] } : null;
  else if (r?.type === "TsumegoNotFramed") ui.note = frameFailureMessage(r.reason);
  repaint();
  return r !== null && r.type !== "Refused";
}

/** 分析 (or Enter in 编题态): the frame is built from 原题面 and the engine analyses it; moves
 *  alternate again, as after Java's 确定. A 墙面间距 still being typed is taken first; out of
 *  range, or not taken (refused, or its save failed), nothing starts. */
export async function startTsumegoAnalysis(): Promise<void> {
  if (unframedTrial(state.view?.tsumego)) return;
  const wall = readWall();
  if (!wall.ok) {
    ui.note = wall.note;
    repaint();
    return;
  }
  if (wall.value !== null && !(await setFrame({ wallDistance: wall.value }))) return;
  ui.note = null;
  const r = await send({ op: "StartAnalysis" });
  if (r?.type === "TsumegoFrameApplied") choosePlacement("alternate", false);
  else if (r?.type === "TsumegoNotFramed") ui.note = frameFailureMessage(r.reason);
  repaint();
}

async function backToRecord(): Promise<void> {
  const r = await send({ op: "Exit", discard: null });
  if (r?.type === "TsumegoNeedsDiscardConfirmation" && (await confirmDiscardProblem("back", r.mode))) await send({ op: "Exit", discard: r.problem });
}

async function exportProblem(): Promise<void> {
  const r = await send({ op: "ExportProblemSgf", suggested_name: `${product("tsumegoProblemFile")}_${saveStamp()}` });
  if (r?.type === "NeedsTsumegoProblemOverwriteConfirmation" && (await confirm(t("LizzieFrame.warning"), t("LizzieFrame.prompt.sgfExists")))) {
    await send({ op: "ExportProblemSgfTo", path: r.path });
  }
}

/** The mode switch: 局部研究 → 死活围墙 isolates the regions (or takes a position a frame fits,
 *  else says to mark a region first); 死活围墙 → 局部研究 goes back to the study or the record's
 *  position, asking first when that drops unsaved 原题面. */
export async function switchTsumegoMode(mode: TsumegoMode): Promise<void> {
  if (state.view?.tsumego?.mode === mode) return;
  ui.note = null;
  let r = await send({ op: "SwitchMode", mode, discard: null });
  if (r?.type === "TsumegoNeedsDiscardConfirmation" && (await confirmDiscardProblem("study", r.mode))) r = await send({ op: "SwitchMode", mode, discard: r.problem });
  if (r?.type === "TsumegoStudyNeedsRegion") ui.note = { key: "tsumegoStudyNeedsRegion", args: [] };
  repaint();
}

/** 切换先手: the study starts again with the other side to play. */
async function flipStudyToPlay(): Promise<void> {
  ui.note = null;
  const r = await send({ op: "FlipStudyToPlay" });
  if (r?.type === "TsumegoStudyRestarted" && r.variations_reset) ui.note = { key: "tsumegoStudyRestarted", args: [] };
  repaint();
}

/** A study number field: `read` checks the typed text, `apply` sends a changed value; a refused
 *  text is marked with its reason and kept until changed. */
function studyField(key: string, label: string, read: (raw: string) => { ok: true; value: number } | { ok: false; note: ProductMessage }, apply: (value: number) => void) {
  const input = document.createElement("input");
  input.type = "text";
  input.inputMode = "decimal";
  input.className = "tb-input";
  input.dataset.key = key;
  input.setAttribute("aria-label", label);
  const enter = () => {
    const checked = read(input.value);
    input.classList.toggle("invalid", !checked.ok);
    input.setAttribute("aria-invalid", String(!checked.ok));
    ui.note = checked.ok ? null : checked.note;
    if (checked.ok) apply(checked.value);
    repaint();
  };
  input.addEventListener("change", enter);
  input.addEventListener("keydown", (e) => {
    if (e.key !== "Enter" || e.isComposing) return;
    e.preventDefault();
    enter();
  });
  return {
    input,
    /** Shows `value` unless the field is being typed in or holds a refused text. */
    show: (value: number) => {
      if (document.activeElement !== input && !floating?.editing(input) && !input.classList.contains("invalid")) input.value = String(value);
    },
    clear: () => {
      input.classList.remove("invalid");
      input.removeAttribute("aria-invalid");
    },
  };
}

const optionsOpen = () => ui.options ?? (window.innerWidth >= 900 && window.innerHeight >= 600);

/** The target block is always in view when parameters are collapsed. Its controls are mounted once
 *  so the detached panel can keep keyboard focus across board updates. */
function targetBlock() {
  const el = document.createElement("div");
  el.className = "ts-target";
  el.dataset.name = "tsumego.target";
  const readout = document.createElement("div");
  readout.className = "ts-target-readout";
  readout.setAttribute("role", "status");
  readout.setAttribute("aria-atomic", "true");
  const line = (name: string, className: string) => {
    const span = document.createElement("span");
    span.className = className;
    span.dataset.name = `tsumego.target.${name}`;
    readout.append(span);
    return span;
  };
  const summary = line("summary", "ts-target-summary");
  const turn = line("turn", "ts-badge");
  const liberties = line("liberties", "ts-komi");
  const objective = line("objective", "ts-note");
  const rule = line("rule", "ts-target-detail ts-note");
  const status = line("status", "ts-target-detail ts-note warning");
  const hint = line("hint", "ts-target-detail ts-note");

  let shown: TsumegoTargetView | null = null;
  function current(button: HTMLButtonElement): TsumegoTargetView | null {
    return shown && state.view?.tsumego?.target?.version === shown.version && button.getAttribute("aria-disabled") !== "true" ? shown : null;
  }
  function pick(button: HTMLButtonElement, picking: TsumegoTargetView["picking"]): void {
    const target = current(button);
    if (target) void send({ op: "PickTarget", picking: target.picking === picking ? null : picking, version: target.version });
  }
  const replace = segment("tsumego.target.replace", product("tsumegoTargetSelect"), () => pick(replace, "Replace"));
  const add = segment("tsumego.target.add", product("tsumegoTargetAdd"), () => pick(add, "Add"));
  const cancel = segment("tsumego.target.cancel", product("tsumegoTargetCancel"), () => pick(cancel, null));
  const clear = segment("tsumego.target.clear", product("tsumegoTargetClear"), () => {
    const target = current(clear);
    if (target) void send({ op: "ClearTarget", version: target.version });
  });
  el.append(readout, capsule("tsumego.target.controls", product("tsumegoTargetLabel"), replace, add, cancel, clear));

  const proofEl = document.createElement("div");
  proofEl.className = "ts-proof";
  proofEl.dataset.name = "tsumego.proof";
  const proofReadout = document.createElement("div");
  proofReadout.className = "ts-proof-readout";
  const proofStatus = document.createElement("span");
  proofStatus.className = "ts-proof-status";
  proofStatus.dataset.name = "tsumego.proof.status";
  proofStatus.setAttribute("role", "status");
  const progress = document.createElement("span");
  progress.className = "ts-komi";
  progress.dataset.name = "tsumego.proof.progress";
  proofReadout.append(proofStatus, progress);
  const finding = (name: string) => {
    const line = document.createElement("span");
    line.className = "ts-komi";
    line.dataset.name = `tsumego.proof.${name}`;
    line.setAttribute("role", "status");
    return line;
  };
  const threatFirst = finding("threatFirst");
  const snapback = finding("snapback");
  const conditions = document.createElement("span");
  conditions.className = "ts-komi";
  conditions.id = "tsumegoProofConditions";
  conditions.dataset.name = "tsumego.proof.conditions";
  const threatCounts = document.createElement("span");
  threatCounts.className = "ts-proof-counts";
  threatCounts.id = "tsumegoProofThreatCounts";
  threatCounts.dataset.name = "tsumego.proof.threatCounts";
  threatCounts.setAttribute("role", "status");

  const threatHint = document.createElement("span");
  threatHint.className = "ts-komi";
  threatHint.id = "tsumegoProofThreatHint";
  threatHint.textContent = product("tsumegoProofThreatHint");
  const threatSettings = document.createElement("div");
  threatSettings.className = "ts-proof-threats";
  threatSettings.id = "tsumegoProofThreatSettings";
  let advancedOpen = false;
  let threatsPending = false;
  const toggleAdvanced = segment("tsumego.proof.threatSettings", product("tsumegoProofAdvanced"), () => {
    advancedOpen = !advancedOpen;
    repaint();
  });
  toggleAdvanced.append(icon("chevron-down"));

  let limitOverride: ProofLimit | null = null;
  let nextLimit: number = DEFAULT_PROOF_LIMIT;
  function currentProof(button: HTMLButtonElement): TsumegoTargetView | null {
    const target = current(button);
    const latest = state.view?.tsumego?.target;
    return target && !proofEl.hidden && target.proof?.task === latest?.proof?.task
      && target.proof?.status === latest?.proof?.status ? target : null;
  }
  const limitButtons = PROOF_LIMITS.map((limit) => {
    const button = segment(`tsumego.proof.limit.${limit}`, product("tsumegoProofLimitValue", limit), () => {
      if (!advancedOpen || !currentProof(button)) return;
      limitOverride = limit;
      repaint();
    });
    return button;
  });
  const limitLabel = product("tsumegoProofNextLimit");
  const limitOptions = capsule("tsumego.proof.limit", limitLabel, caption(limitLabel), ...limitButtons);
  limitOptions.id = "tsumegoProofLimitOptions";
  toggleAdvanced.setAttribute("aria-controls", `${limitOptions.id} ${threatSettings.id}`);

  const range = document.createElement("span");
  range.className = "ts-note warning";
  range.id = "tsumegoProofThreatRange";
  range.setAttribute("role", "status");
  range.textContent = product("tsumegoProofThreatRange");
  function threatField(side: "black" | "white", label: string) {
    const input = document.createElement("input");
    input.type = "text";
    input.inputMode = "numeric";
    input.className = "tb-input";
    input.dataset.key = `tsumego.proof.${side}Threats`;
    input.min = "0";
    input.max = "9";
    input.setAttribute("aria-label", label);
    input.setAttribute("aria-describedby", `${threatHint.id} ${range.id}`);
    const group = caption(label);
    group.append(stepper(input));
    const marker = (invalid: boolean) => {
      input.classList.toggle("invalid", invalid);
      if (invalid) input.setAttribute("aria-invalid", "true");
      else input.removeAttribute("aria-invalid");
    };
    const apply = async () => {
      const target = current(toggleAdvanced);
      if (!target || proofEl.hidden || !advancedOpen || threatsPending) return;
      const raw = input.value.trim();
      const valid = /^[0-9]$/.test(raw);
      marker(!valid);
      if (!valid) {
        repaint();
        return;
      }
      const value = Number(raw);
      const black = side === "black" ? value : target.black_threats;
      const white = side === "white" ? value : target.white_threats;
      if (black !== target.black_threats || white !== target.white_threats) {
        threatsPending = true;
        repaint();
        await send({ op: "SetProofThreats", version: target.version, black, white });
        threatsPending = false;
      }
      const latest = state.view?.tsumego?.target;
      if (latest) input.value = String(side === "black" ? latest.black_threats : latest.white_threats);
      repaint();
    };
    input.addEventListener("change", () => void apply());
    input.addEventListener("keydown", (e) => {
      if (e.key !== "Enter" || e.isComposing) return;
      e.preventDefault();
      void apply();
    });
    return {
      el: capsule(`${input.dataset.key}.field`, "", group),
      commitDraft(value: number) {
        if (input.value.trim() === String(value) && !input.classList.contains("invalid")) return false;
        void apply();
        return true;
      },
      invalid: () => input.classList.contains("invalid"),
      show(value: number, reset: boolean) {
        input.readOnly = threatsPending;
        if (reset) marker(false);
        if (reset || (document.activeElement !== input && !floating?.editing(input) && !input.classList.contains("invalid"))) {
          const text = String(value);
          if (input.value !== text) input.value = text;
        }
      },
    };
  }
  const blackThreats = threatField("black", product("tsumegoProofThreatBlack"));
  const whiteThreats = threatField("white", product("tsumegoProofThreatWhite"));
  threatSettings.append(blackThreats.el, whiteThreats.el, range);

  function browse(button: HTMLButtonElement, path: number[] | null): void {
    const target = current(button);
    if (!target?.proof || target.picking || threatsPending) return;
    void send({ op: "BrowseProof", version: target.version, task: target.proof.task, path });
  }
  const review = segment("tsumego.proof.review", "", () => browse(review, shown?.proof?.branch ? null : []));
  const back = segment("tsumego.proof.back", product("tsumegoProofBack"), () => {
    const path = shown?.proof?.branch?.path;
    if (path?.length) browse(back, path.slice(0, -1));
  });
  const reviewControls = capsule("tsumego.proof.reviewControls", "", review, back);
  const preview = document.createElement("div");
  preview.className = "ts-proof-preview";
  let previewKey = "";
  function showBranch(branch: ProofBranch, coord: (point: Point) => string, key: string): void {
    const next = `${key}:${branch.path.join(".")}`;
    if (previewKey === next) return;
    previewKey = next;
    const label = (step: ProofStep) => {
      const side = product(step.color === "Black" ? "tsumegoTargetBlack" : "tsumegoTargetWhite");
      const move = step.kind === "Play" ? coord(step.point) : step.kind === "Pass" ? product("tsumegoProofPass")
        : product("tsumegoProofExchange", coord(step.unlocks), step.remaining);
      return `${side} ${move}`;
    };
    const title = document.createElement("span");
    title.className = "ts-proof-status";
    title.textContent = product(`tsumegoProof${branch.kind}`);
    const moves = document.createElement("div");
    moves.className = "ts-proof-actions";
    branch.choices.forEach((step, i) => {
      const button = segment(`tsumego.proof.choice.${i}`, label(step), () => {
        if (previewKey === next) browse(button, [...branch.path, i]);
      });
      moves.append(capsule(`tsumego.proof.edge.${i}`, "", button));
    });
    preview.replaceChildren(branch.trail.map(label).join(" → "), title, moves);
  }

  let proofOp: "StartProof" | "StopProof" | "TryProof" = "StartProof";
  let proofPending = false;
  const proofAction = segment("tsumego.proof.action", "", async () => {
    const target = currentProof(proofAction);
    if (!target || proofPending) return;
    const op = proofOp;
    // Tool buttons keep field focus, so a click may arrive before change.
    // Consume that click as confirmation, never as a trial of the old proof.
    if (op !== "StopProof" && advancedOpen && (threatsPending
      || blackThreats.commitDraft(target.black_threats) || whiteThreats.commitDraft(target.white_threats))) return;
    const branch = target.proof?.branch;
    const identity = { version: target.version, task: target.proof?.task ?? "" };
    if (branch && !branch.trial) return;
    const command: TsumegoCommand = branch ? { op: "TryBranch", ...identity, path: branch.path }
      : op === "StartProof" ? { op, ...identity, limit: nextLimit } : { op, ...identity };
    proofPending = true;
    repaint();
    try {
      await send(command);
    } finally {
      proofPending = false;
      repaint();
    }
  });
  proofAction.dataset.name = "tsumego.proof.action";
  proofAction.setAttribute("aria-describedby", `${conditions.id} ${threatCounts.id}`);
  const proofActions = document.createElement("div");
  proofActions.className = "ts-proof-actions";
  proofActions.append(capsule("tsumego.proof.controls", "", proofAction), capsule("tsumego.proof.settingsToggle", "", toggleAdvanced));
  proofActions.append(reviewControls);
  proofEl.append(proofReadout, threatFirst, snapback, threatCounts, conditions, proofActions, preview, limitOptions, threatHint, threatSettings);
  el.prepend(proofEl);

  const reference = document.createElement("div");
  reference.className = "ts-proof-actions";
  reference.dataset.name = "tsumego.reference";
  const source = document.createElement("span");
  source.className = "ts-note";
  const ask = segment("tsumego.ask", product("tsumegoAsk"), () => {
    const target = current(ask);
    if (target) void send({ op: "RequestReference", version: target.version });
  });
  const suggestions = document.createElement("div");
  suggestions.className = "ts-proof-actions";
  reference.append(capsule("tsumego.request", "", ask), source, suggestions);
  el.append(reference);

  // A rank can change while a tool-window click is in flight. Keep the control
  // identity bound to a process and intersection, independent of visits and order.
  let lastChoices = "";
  function showReference(target: TsumegoTargetView, coord: (p: Point) => string): void {
    const view = state.view!;
    const engine = view.engine;
    const fg = engine.foreground;
    const failed = engine.down || engine.unrestored || view.tsumego?.reference_error;
    // The first request supplies the position to sync; it only needs a ready process.
    const available = !failed && fg?.katago && fg.can_analyse && engine.engines[fg.index]?.state === "Ready" && !engine.mismatch;
    const analysis = available && view.analysis?.engine === fg.name && view.analysis.node === view.position.node && view.analysis.to_play === target.to_play
      ? view.analysis : null;
    const blocked = !!target.picking || threatsPending || proofPending;
    greyed(ask, !available || blocked);
    // AI 读棋 lists its suggestions itself: none from the ordinary analysis is no news beside them.
    const waiting = view.tsumego?.reading?.candidates.length ? "" : product("tsumegoWaiting");
    setText(source, failed ? product("tsumegoError") : !available ? product("tsumegoOffline")
      : !analysis ? waiting : product("tsumegoSource", fg.name));
    const moves = analysis?.candidates.slice(0, 3).flatMap(c => c.point ? [c.point] : []) ?? [];
    const key = JSON.stringify([target.version, fg?.instance, analysis?.engine, moves, moves.map(coord), blocked]);
    if (key === lastChoices) return;
    lastChoices = key;
    suggestions.replaceChildren();
    if (!analysis || !fg) return;
    for (const point of moves) {
      const id = `tsumego.try.${fg.instance}.${point.x}.${point.y}`;
      const button = segment(id, product("tsumegoTry", coord(point)), () => {
        if (!current(button) || !suggestions.contains(button)) return;
        void send({ op: "TryReference", version: target.version, engine: analysis.engine, point });
      });
      greyed(button, blocked);
      suggestions.append(capsule(`${id}.choice`, "", button));
    }
  }

  let coordinates: { key: string; cols: string[]; rows: string[] } | undefined;
  return {
    el,
    show(s: TsumegoSessionView): void {
      const previousVersion = shown?.version;
      const previousTask = shown?.proof?.task;
      const target = shown = s.target;
      if (previousVersion !== target?.version || previousTask !== target?.proof?.task) limitOverride = null;
      el.hidden = !target;
      if (!target) return;

      const { picking, color, anchors, status: condition, to_play: toPlay, proof, black_threats: black, white_threats: white } = target;
      const ready = condition === "Ready";
      const selected = ready && color !== null;
      reference.hidden = !selected;
      const running = proof?.status === "Running";
      const proved = proof?.status === "Alive" || proof?.status === "Dead" || proof?.status === "Seki";
      const branch = proof?.branch;
      reviewControls.hidden = !proved;
      greyed(review, !!picking || threatsPending);
      setText(review, product(branch ? "tsumegoProofClose" : "tsumegoProofReview"));
      back.hidden = !branch?.path.length;
      preview.hidden = !branch;
      proofAction.parentElement!.hidden = !!branch && !branch.trial;
      const first = branch ? branch.trial : proved && !proof.threat_first ? proof.first : null;
      let firstCoordinate = "";
      let title = product("tsumegoTargetNone");
      if (color !== null && anchors.length) {
        const style = state.view?.settings.display.coordinateStyle ?? "Normal";
        const { width, height } = s.board_size;
        const key = `${style}/${width}/${height}`;
        if (coordinates?.key !== key) coordinates = { key, ...coordinateLabels(style, width, height) };
        const { cols, rows } = coordinates;
        const coord = ({ x, y }: Point) => /^\d/.test(cols[x]) ? `(${cols[x]}, ${rows[y]})` : `${cols[x]}${rows[y]}`;
        if (selected) showReference(target, coord);
        title = product("tsumegoTargetSummary", product(color === "Black" ? "tsumegoTargetBlack" : "tsumegoTargetWhite"), anchors.map(coord).join(", "));
        if (first) firstCoordinate = coord(first);
        if (branch) showBranch(branch, coord, `${key}:${proof.task}`);
      }
      setText(summary, title);
      setText(liberties, selected ? product("tsumegoTargetLiberties", target.liberties.length) : "");
      setText(turn, product(toPlay === "Black" ? "tsumegoTargetBlackTurn" : "tsumegoTargetWhiteTurn"));
      setText(objective, selected ? product(toPlay === color ? "tsumegoTargetLive" : "tsumegoTargetKill") : "");
      setText(rule, selected && anchors.length > 1 ? product("tsumegoTargetMultiple") : "");
      setText(status, ready ? "" : product({ Changed: "tsumegoTargetChanged", Outside: "tsumegoTargetOutside", Captured: "tsumegoTargetCaptured" }[condition]));
      setText(hint, picking ? product(picking === "Add" ? "tsumegoTargetPickAdd" : "tsumegoTargetPickReplace") : "");
      setText(replace, product(color === null ? "tsumegoTargetSelect" : "tsumegoTargetReplace"));
      setOn(replace, picking === "Replace");
      setOn(add, picking === "Add");
      greyed(replace, condition === "Outside");
      greyed(add, !selected);
      greyed(cancel, !picking);
      greyed(clear, ready && color === null);

      proofEl.hidden = !selected;
      if (!selected) return;
      const exhausted = proof?.status === "Nodes" || proof?.status === "Depth";
      const lastLimit = proof?.limit ?? DEFAULT_PROOF_LIMIT;
      const suggestedLimit = exhausted ? PROOF_LIMITS.find((limit) => limit > lastLimit) ?? lastLimit : lastLimit;
      nextLimit = limitOverride ?? suggestedLimit;
      setText(proofStatus, product(proof ? PROOF_STATUS[proof.status] : "tsumegoProofUnverified"));
      setText(progress, proof ? product("tsumegoProofProgress", proof.used, proof.limit) : product("tsumegoProofLimit", nextLimit));
      setText(conditions, product("tsumegoProofConditions", PROOF_DEPTH[proof?.limit ?? nextLimit]));
      threatFirst.hidden = !proof?.threat_first;
      setText(threatFirst, proof?.threat_first ? product("tsumegoProofThreatFirst") : "");
      snapback.hidden = !proof?.snapback;
      setText(snapback, proof?.snapback ? product("tsumegoProofSnapback") : "");
      setText(threatCounts, product("tsumegoProofThreatCounts", black, white));
      toggleAdvanced.setAttribute("aria-expanded", String(advancedOpen));
      toggleAdvanced.classList.toggle("on", advancedOpen);
      limitOptions.hidden = !advancedOpen;
      threatSettings.hidden = !advancedOpen;
      threatHint.hidden = !advancedOpen && black === 0 && white === 0;
      const resetFields = !advancedOpen || previousVersion !== target.version;
      blackThreats.show(black, resetFields);
      whiteThreats.show(white, resetFields);
      range.hidden = !blackThreats.invalid() && !whiteThreats.invalid();
      proofOp = running ? "StopProof" : firstCoordinate ? "TryProof" : "StartProof";
      setText(proofAction, branch ? product("tsumegoProofTrial", firstCoordinate)
        : running ? product("tsumegoProofStop") : firstCoordinate ? product("tsumegoProofTry", firstCoordinate)
        : exhausted && nextLimit > lastLimit ? product("tsumegoProofDeepen", nextLimit)
        : proof?.status === "Nodes" || proof?.status === "Stopped" ? product("tsumegoProofContinue", nextLimit)
        : product(proof ? "tsumegoProofRestart" : "tsumegoProofStart"));
      proofAction.classList.toggle("ts-proof-primary", !running);
      const actionUnavailable = proofPending || threatsPending || !running && picking !== null;
      greyed(proofAction, actionUnavailable);
      const canChooseLimit = !actionUnavailable && proofOp === "StartProof" && !branch;
      limitButtons.forEach((button, i) => {
        setOn(button, PROOF_LIMITS[i] === nextLimit);
        greyed(button, !canChooseLimit);
      });
    },
  };
}

/** Mount once, retaining focus and drafts across view updates. */
export function bindTsumegoPanel(onLayout: () => void): void {
  layoutChanged = onLayout;
  const panel = document.createElement("div");
  panel.className = "ts-panel";
  panel.dataset.name = "tsumegoBar";
  panel.setAttribute("role", "group");
  panel.setAttribute("aria-label", product("tsumegoBar"));
  panel.hidden = true;
  // Enter and Space press the focused button, once per press, and go no further (Space would
  // toggle the analysis, Enter start it).
  panel.addEventListener("keydown", (e) => {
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

  // ---- the session line
  const title = document.createElement("span");
  title.className = "ts-title";
  title.append(icon("move"), product("tsumegoBar"));
  const pin = iconSegment("tsumego.pin", "pin", product("tsumegoPin"));
  const hide = iconSegment("tsumego.hide", "minus", product("tsumegoHide"));
  const header = document.createElement("div");
  header.className = "ts-header";
  const dock = segment("tsumego.dock", product("tsumegoDetach"));
  header.append(title, pin, dock, hide);
  const frameMode = segment("tsumego.mode.frame", product("tsumegoModeFrame"), () => void switchTsumegoMode("Frame"));
  const studyMode = segment("tsumego.mode.study", product("tsumegoModeStudy"), () => void switchTsumegoMode("LocalStudy"));
  const editPhase = segment("tsumego.phase.edit", product("tsumegoPhaseEdit"), () => {
    ui.note = null;
    void send({ op: "SwitchToEditing" });
  });
  const analyzePhase = segment("tsumego.phase.analyze", product("tsumegoPhaseAnalyze"), () => void startTsumegoAnalysis());
  const trial = document.createElement("span");
  trial.className = "ts-badge";
  trial.dataset.name = "tsumego.originalTrial";
  trial.textContent = product("tsumegoOriginalTrial");
  const badge = document.createElement("span");
  badge.className = "ts-badge";
  badge.dataset.name = "tsumego.attacker";
  const komi = document.createElement("span");
  komi.className = "ts-komi";
  komi.dataset.name = "tsumego.komi";
  const studyKomi = document.createElement("span");
  studyKomi.className = "ts-badge ts-study-komi";
  studyKomi.dataset.name = "tsumego.studyKomi";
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
  const exportSegment = segment("tsumego.exportProblem", product("tsumegoExportProblem"), () => void exportProblem(), product("tsumegoExportProblemTip"));
  const save = capsule("tsumego.save", "", segment("tsumego.saveAs", product("tsumegoSaveAs"), () => void saveRecordAs()), exportSegment);
  const actions = document.createElement("span");
  actions.className = "ts-actions";
  actions.append(leave, save);
  const main = document.createElement("div");
  main.className = "ts-row";
  const phase = capsule("tsumego.phase", "", editPhase, analyzePhase);
  const target = targetBlock();
  const reading = readingBlock(segment, repaint);
  main.append(capsule("tsumego.mode", product("tsumegoMode"), frameMode, studyMode), phase, trial, badge, komi, studyKomi, reading.head, reading.el, target.el, notes);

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
  const importToggle = (remote: boolean) => {
    const label = product(remote ? "importReadingRemote" : "importReadingLocal");
    const control = segment(`tsumego.importReading.${remote ? "remote" : "local"}`, label, () => void toggle());
    async function toggle(): Promise<void> {
      const reading = state.view?.importReading;
      if (!reading || control.getAttribute("aria-disabled") === "true") return;
      const { version, destination } = reading;
      const enabled = !(remote ? reading.remote : reading.local);
      if (control.dataset.action !== readingActionKey(version, String(enabled))) return;
      const record = shownRecord();
      const current = currentToolConfirmation();
      if (remote && enabled) {
        if (!destination || (await optionDialog(product("importReadingRemoteTitle"), product("importReadingRemoteConsent", destination), [
          [product("importReadingRemoteAllow"), "tsumego.importReading.allowRemote"],
          [product("cancel"), "tsumego.importReading.cancelRemote"],
        ], 1)) !== 0 || current?.() === false) return;
      }
      await run({ type: "Tsumego", op: { op: "SetImportReading", version, remote, enabled } }, record);
    }
    return control;
  };
  const localImport = importToggle(false);
  const remoteImport = importToggle(true);
  const frameOptions = document.createElement("span");
  frameOptions.className = "ts-group";
  frameOptions.append(toPlay.el, attacker.el, koThreat.el, capsule("tsumego.wallDistance", wallName, wallGroup), capsule("tsumego.toggles", "", boxOnly, preview));
  frameOptions.append(capsule("tsumego.importReading", "", localImport, remoteImport));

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
  // Where problems come from: the screen, a picture file, the clipboard's picture.
  const sources = capsule("tsumego.sources", "",
    segment("tsumego.capture", t("TsumeGoFrame.btnCapture"), openCaptureFrame),
    segment("tsumego.openPicture", t("Menu.openTsumegoImage"), () => void openProblemPicture()),
    segment("tsumego.pastePicture", t("Menu.pasteTsumegoImage"), () => void pasteProblemPicture()));
  // 原题面's own side to play (what 先手方 继承 takes, and what 仅导出原题面 and 保留到主棋盘 keep).
  const problemSide = choices("tsumego.problemToPlay", product("tsumegoProblemToPlay"), [
    ["Black", t("TsumeGoFrame.rdoBlackToPlay")],
    ["White", t("TsumeGoFrame.rdoWhiteToPlay")],
  ], (color: Stone) => void send({ op: "SetProblemToPlay", color }));
  const problemTools = document.createElement("span");
  problemTools.className = "ts-group";
  problemTools.append(problemSide.el, capsule("tsumego.clearCap", "", clear), align, shift, sources);

  // ---- 局部研究's controls, in place of 死活围墙's
  const regionTool = segment("tsumego.regionTool", product("tsumegoRegionTool"), () => {
    setStudyTool(!studyToolLit());
    repaint();
  }, product("tsumegoRegionToolTip"));
  const undoRegion = segment("tsumego.undoRegion", product("tsumegoUndoRegion"), () => void send({ op: "UndoStudyRegion" }));
  const clearRegions = segment("tsumego.clearRegions", product("tsumegoClearRegions"), () => void send({ op: "ClearStudyRegions" }));
  const depthName = product("tsumegoDepth");
  const depthCaption = caption(depthName);
  depthCaption.title = product("tsumegoDepthTip");
  const depthPresets = STUDY_DEPTHS.map((depth) => segment(`tsumego.depth.${depth}`, String(depth), () => void send({ op: "SetStudyDepth", depth })));
  const depth = studyField("tsumego.depth", product("tsumegoDepthCustom"), readStudyDepth, (value) => {
    if (value !== state.view?.tsumego?.study?.depth) void send({ op: "SetStudyDepth", depth: value });
  });
  depth.input.inputMode = "numeric";
  depth.input.min = String(MIN_STUDY_DEPTH);
  depth.input.max = String(MAX_STUDY_DEPTH);
  const depthField = document.createElement("span");
  depthField.className = "tb-group";
  depthField.append(stepper(depth.input));
  const komiName = product("tsumegoKomi");
  const komiField = studyField("tsumego.studyKomiField", komiName, readStudyKomi, (value) => {
    if (value !== state.view?.tsumego?.study?.komi) void send({ op: "SetStudyKomi", komi: value });
  });
  komiField.input.min = String(-MAX_STUDY_KOMI);
  komiField.input.max = String(MAX_STUDY_KOMI);
  komiField.input.step = "0.5";
  const komiGroup = caption(komiName);
  komiGroup.append(stepper(komiField.input));
  // While 计算中 the press waits for the lead already asked for; greyed for the engine, the core
  // says why.
  const balance = segment("tsumego.balanceKomi", product("tsumegoBalanceKomi"), () => {
    if (!state.view?.tsumego?.study?.balancing) void send({ op: "BalanceKomi" });
  });
  const cancelBalance = segment("tsumego.cancelBalance", product("tsumegoCancelBalance"), () => void send({ op: "CancelBalanceKomi" }));
  const resetKomi = segment("tsumego.resetKomi", product("tsumegoResetKomi"), () => {
    if (state.view?.tsumego?.study?.komi_locked) void send({ op: "ResetStudyKomi" });
  });
  const startName = product("tsumegoStartToPlay");
  const startToPlay = choices("tsumego.startToPlay", startName, [
    ["Black", t("TsumeGoFrame.rdoBlackToPlay")],
    ["White", t("TsumeGoFrame.rdoWhiteToPlay")],
  ], (color: Stone) => {
    if (color !== state.view?.tsumego?.study?.to_play) void flipStudyToPlay();
  });
  startToPlay.el.title = product("tsumegoStartToPlayTip");
  const isolate = segment("tsumego.isolate", product("tsumegoIsolate"), () => void switchTsumegoMode("Frame"), product("tsumegoIsolateTip"));
  const studyTools = document.createElement("span");
  studyTools.className = "ts-group";
  studyTools.append(
    capsule("tsumego.regions", "", regionTool, undoRegion, clearRegions),
    capsule("tsumego.depthCap", depthName, depthCaption, ...depthPresets, depthField),
    capsule("tsumego.komiCap", komiName, komiGroup, balance, cancelBalance, resetKomi),
    startToPlay.el,
    capsule("tsumego.isolateCap", "", isolate),
  );

  const second = document.createElement("div");
  second.className = "ts-row";
  second.id = "tsumegoOptions";
  second.append(frameOptions, studyTools);
  main.append(problemTools, capsule("tsumego.optionsToggle", "", options));
  panel.append(header, main, second, actions);
  document.getElementById("bottombar")!.before(panel);
  host = panel;
  for (const input of panel.querySelectorAll("input")) {
    input.parentElement!.querySelectorAll<HTMLElement>(".ds-stepper-arrows > span").forEach((el, i) => {
      el.dataset.key = `${input.dataset.key}.${i ? "down" : "up"}`;
    });
  }
  floating = floatingPanel(panel, title, pin, hide, dock);
  // 参数 left to the window opens and closes with it.
  window.addEventListener("resize", () => {
    if (ui.options === null) repaint();
  });

  let notesShown = "";
  paint = (s) => {
    const editing = s.phase === "Editing";
    const study = s.study;
    const originalTrial = unframedTrial(s);
    firstKey = (s.study ? studyMode : s.phase === "Editing" ? analyzePhase : editPhase).dataset.key!;
    setOn(frameMode, !study);
    setOn(studyMode, !!study);
    phase.hidden = !!study;
    setOn(editPhase, editing);
    analyzePhase.hidden = originalTrial;
    trial.hidden = !originalTrial;
    setOn(analyzePhase, !editing);
    analyzePhase.title = editing ? product("tsumegoStartAnalysisTip") : "";
    const resolved: Stone | null = study ? null : autoAttacker(s);
    setText(badge, resolved ? product(resolved === "Black" ? "tsumegoAutoBlack" : "tsumegoAutoWhite") : "");
    badge.hidden = !resolved;
    const k = study ? null : frameKomi(s);
    setText(komi, k === null ? "" : product("tsumegoFrameKomi", String(k)));
    komi.hidden = k === null;
    const locked = study ? studyKomiBadge(study, s.origin_komi) : null;
    setText(studyKomi, locked ? product(locked.key, ...locked.args) : "");
    studyKomi.hidden = !locked;
    target.show(s);
    reading.show(s);
    const proof = s.target?.proof?.status;
    // A proved result goes above the whole reading, whose state and buttons stay together.
    const following = proof === "Alive" || proof === "Dead" || proof === "Seki" ? reading.head : notes;
    if (target.el.nextElementSibling !== following) {
      const active = document.activeElement;
      main.insertBefore(target.el, following);
      if (active instanceof HTMLElement && target.el.contains(active)) active.focus({ preventScroll: true });
    }
    exportSegment.hidden = !!study;
    const open = optionsOpen();
    setOn(options, open);
    options.setAttribute("aria-expanded", String(open));
    options.hidden = originalTrial;
    second.hidden = originalTrial || !open;
    frameOptions.hidden = !!study;
    const importReading = state.view?.importReading;
    if (importReading) {
      const { local, remote, destination, version } = importReading;
      setOn(localImport, local);
      setOn(remoteImport, remote);
      localImport.dataset.action = readingActionKey(version, String(!local));
      remoteImport.dataset.action = remote || destination ? readingActionKey(version, String(!remote)) : "";
      greyed(remoteImport, !remote && !destination);
      remoteImport.title = remote || destination ? "" : product("importReadingRemoteUnavailable");
    }
    studyTools.hidden = !study;
    toPlay.set(s.frame.toPlay);
    problemSide.set(s.problem_to_play);
    attacker.set(s.frame.attacker);
    koThreat.set(s.frame.koThreat);
    wall.min = String(s.wall_distance_min);
    wall.max = String(s.wall_distance_max);
    if (document.activeElement !== wall && !floating?.editing(wall) && !wall.classList.contains("invalid")) wall.value = String(s.frame.wallDistance);
    setOn(boxOnly, s.frame.allowBoxOnly);
    setOn(preview, ui.preview);
    preview.hidden = !editing;
    problemTools.hidden = !editing || !!study;
    if (study) {
      setOn(regionTool, studyToolLit());
      // Greyed segments stay in the Tab order (aria-disabled) and do nothing when pressed.
      greyed(undoRegion, study.regions.length === 0);
      greyed(clearRegions, study.regions.length === 0);
      depthPresets.forEach((b, i) => setOn(b, STUDY_DEPTHS[i] === study.depth));
      depth.show(study.depth);
      komiField.show(study.komi);
      // Greyed with its reason: pressing it says why.
      const refusal = balanceRefusal(study);
      const busy = study.balancing;
      setText(balance, product(busy ? "tsumegoBalancing" : study.komi_locked ? "tsumegoRebalance" : "tsumegoBalanceKomi"));
      balance.title = refusal ? product(refusal) : product("tsumegoBalanceKomiTip");
      greyed(balance, !!refusal || busy);
      balance.setAttribute("aria-busy", String(busy));
      cancelBalance.hidden = !busy;
      greyed(resetKomi, !study.komi_locked);
      startToPlay.set(study.to_play);
    }
    // A refusal about the session as it stood goes once the session no longer says so; a typed
    // 墙面间距 out of range keeps its own note while the field is marked.
    const draftNote = wall.classList.contains("invalid") && (ui.note?.key === "tsumegoWallDistanceRange" || ui.note?.key === "tsumegoBoardTooSmall");
    if (ui.note && !draftNote && noteOutlived(ui.note, s)) ui.note = null;
    const shown = sessionNotes(s);
    if (s.applied || s.target?.status === "Ready" && s.target.color && s.mode === "Frame") {
      const secondary = state.view?.secondary;
      const addAnalysis = (analysis: NonNullable<typeof state.view>["analysis"] | undefined, label: string) => {
        if (!analysis) return;
        const args = [label];
        if (!analysis.candidates.length) shown.push({ key: "tsumegoNoLocal", args });
        if (analysis.ko_threats.length) shown.push({ key: "tsumegoOutsideKo", args: [label, analysis.ko_threats.join(", ")] });
      };
      addAnalysis(state.view?.analysis, secondary ? product("tsumegoMainEngine") : "");
      if (secondary) addAnalysis(secondary.analysis, product("tsumegoSubEngine"));
    }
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
  clearFields = () => {
    wall.classList.remove("invalid");
    wall.removeAttribute("aria-invalid");
    depth.clear();
    komiField.clear();
  };
}

let shownState: string | null = null;

/** Shows, updates or hides the panel for the latest view. A session starting takes the keyboard to
 *  the panel (Enter then starts the analysis); a session ending, or changing its mode or phase,
 *  forgets the panel's notes; leaving 局部研究 puts 框选／追加区域 out. */
export function refreshTsumegoPanel(s: TsumegoSessionView | null): void {
  if (!host) return;
  const was = shownState;
  shownState = s ? `${s.mode}/${s.phase}` : null;
  if (was !== shownState) ui.note = null;
  if (!s?.study) setStudyTool(false);
  if (!s) {
    if (was !== null) floating?.close();
    return;
  }
  if (was === null) clearFields?.();
  paint?.(s);
  if (was !== shownState) floating?.show(was === null, firstKey);
  else floating?.publish();
}

/** Shift+E while a session runs: the keyboard goes to the panel. */
export function focusTsumegoPanel(): void {
  repaint();
  floating?.show(false, firstKey);
}

/** What the acceptance channel reports of the panel: its box, the notes, the control holding the
 *  keyboard, and each control with whether Tab reaches it and whether its label is cut. */
export function tsumegoPanelReport() {
  const remote = floating?.report();
  if (!host || (host.hidden && !remote)) return null;
  const box = (e: Element) => {
    const r = e.getBoundingClientRect();
    return { x: Math.round(r.left), y: Math.round(r.top), w: Math.round(r.width), h: Math.round(r.height) };
  };
  const target = host.querySelector<HTMLElement>('[data-name="tsumego.target"]:not([hidden]) .ts-target-readout');
  const proof = host.querySelector<HTMLElement>('[data-name="tsumego.target"]:not([hidden]) .ts-proof:not([hidden])');
  const reading = host.querySelector<HTMLElement>('[data-name="tsumego.reading"]:not([hidden])');
  return {
    rect: box(host),
    preview: ui.preview,
    optionsOpen: !unframedTrial(state.view?.tsumego) && optionsOpen(),
    badge: host.querySelector<HTMLElement>('.ts-badge[data-name="tsumego.attacker"]:not([hidden])')?.textContent ?? null,
    komi: host.querySelector<HTMLElement>('[data-name="tsumego.komi"]:not([hidden])')?.textContent ?? null,
    studyKomi: host.querySelector<HTMLElement>(".ts-study-komi:not([hidden])")?.textContent ?? null,
    reference: host.querySelector<HTMLElement>('[data-name="tsumego.target"]:not([hidden]) [data-name="tsumego.reference"]:not([hidden])')?.innerText ?? null,
    reading: reading ? {
      status: host.querySelector('[data-name="tsumego.reading.status"]')?.textContent ?? "",
      source: host.querySelector('[data-name="tsumego.reading.source"]:not([hidden])')?.textContent ?? "",
      range: host.querySelector('[data-name="tsumego.reading.range"]')?.textContent ?? "",
      visits: host.querySelector('[data-name="tsumego.reading.visits"]:not([hidden])')?.textContent ?? "",
      start: host.querySelector('[data-name="tsumego.reading.start"]:not([hidden])')?.textContent ?? null,
      budget: host.querySelector('[data-name="tsumego.reading.budget"]:not([hidden])')?.textContent ?? null,
      candidates: [...reading.querySelectorAll<HTMLElement>('[data-name="tsumego.reading.candidates"] button')].map((button) => ({
        key: button.dataset.key, text: button.textContent, selected: button.getAttribute("aria-pressed") === "true",
      })),
      replies: [...reading.querySelectorAll<HTMLElement>('[data-name="tsumego.reading.replyChoices"] button')].map((button) => ({
        key: button.dataset.key, text: button.textContent, selected: button.getAttribute("aria-pressed") === "true",
      })),
      preview: reading.querySelector('[data-name="tsumego.reading.preview"]:not([hidden]) [data-name="tsumego.reading.sequence"]')?.textContent ?? null,
      end: reading.querySelector('[data-name="tsumego.reading.preview"]:not([hidden]) [data-name="tsumego.reading.end"]')?.textContent ?? null,
    } : null,
    target: target ? Array.from(target.children, (line) => line.textContent).filter(Boolean).join("\n") : null,
    proof: proof ? {
      status: proof.querySelector('[data-name="tsumego.proof.status"]')?.textContent ?? "",
      progress: proof.querySelector('[data-name="tsumego.proof.progress"]')?.textContent ?? "",
      action: proof.querySelector('[data-name="tsumego.proof.action"]')?.textContent ?? "",
      conditions: proof.querySelector('[data-name="tsumego.proof.conditions"]')?.textContent ?? "",
      threatCounts: proof.querySelector('[data-name="tsumego.proof.threatCounts"]')?.textContent ?? "",
      threatFirst: proof.querySelector('[data-name="tsumego.proof.threatFirst"]')?.textContent ?? "",
      snapback: proof.querySelector('[data-name="tsumego.proof.snapback"]')?.textContent ?? "",
      threatsOpen: proof.querySelector('[data-key="tsumego.proof.threatSettings"]')?.getAttribute("aria-expanded") === "true",
    } : null,
    regionTool: studyToolLit(),
    notes: [...host.querySelectorAll<HTMLElement>(".ts-notes .ts-note")].map((n) => ({ text: n.textContent ?? "", warning: n.classList.contains("warning") })),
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
    ...(remote && { ...remote, window: "tsumego-tool" }),
  };
}
