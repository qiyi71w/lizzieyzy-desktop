// 验证死活: the groups chosen on the board, the search on this computer with its limits, and the
// proof browsed and tried. It runs beside the engine and needs none. One set of controls stands on
// whichever page shows it.
import { registerViewHandler, state } from "../app";
import type { Point, ProofBranch, ProofStep, TsumegoCommand, TsumegoSessionView, TsumegoTargetRefusal, TsumegoTargetView } from "../contract/generated";
import { stepper } from "../design/stepper";
import { product } from "../i18n";
import { openBranch, proofAction, proofResult } from "./model";
import { box, capsule, caption, greyed, type Part, pointNames, section, segment, send, setOn, setText, shell, text, ui } from "./parts";

const PROOF_LIMITS = [10_000, 100_000, 1_000_000] as const;
type ProofLimit = typeof PROOF_LIMITS[number];

/** Why the last click of 选棋块 changed nothing, while the selection it was made on stands. */
let refused: { reason: TsumegoTargetRefusal; version: string } | null = null;

/** The version the last click led to, and those the board showed on the way there. */
let clicked: { now: string; before: string[] } | null = null;
let clicks: Promise<void> = Promise.resolve();

/** 选棋块: a click at `point` on a board that showed version `seen`. Quick clicks come before the
 *  view of the one before: each waits for it and counts on the selection it left. */
export function clickTarget(point: Point, seen = state.view?.tsumego?.target?.version): void {
  if (seen) clicks = clicks.then(() => click(point, seen));
}

async function click(point: Point, seen: string): Promise<void> {
  const from = state.view;
  const version = from?.tsumego?.target?.version;
  if (!version) return;
  const before = clicked?.now === version ? clicked.before : [];
  if (seen !== version && !before.includes(seen)) return;
  const r = await send({ op: "SelectTarget", point, version });
  refused = r?.type === "TsumegoTargetRefused" ? { reason: r.reason, version } : null;
  if (r?.type === "Done") {
    await targetLeaves(version);
    const now = state.view?.tsumego?.target?.version;
    const here = state.view?.document.id === from.document.id && state.view.position.node === from.position.node;
    clicked = now && here ? { now, before: [...before, version] } : null;
  }
  shell.repaint();
}

/** Resolves once the shown target is no longer `version`. */
function targetLeaves(version: string): Promise<void> {
  const { promise, resolve } = Promise.withResolvers<void>();
  if (state.view?.tsumego?.target?.version !== version) resolve();
  else {
    const stop = registerViewHandler((view) => {
      if (view.tsumego?.target?.version === version) return;
      stop();
      resolve();
    });
  }
  return promise;
}

/** 选好了, a right click or Escape: ends 选棋块 with what is selected. Whether it was on. */
export function endPicking(): boolean {
  const target = state.view?.tsumego?.target;
  if (!target?.picking) return false;
  void send({ op: "PickTarget", picking: false, version: target.version });
  return true;
}

export interface VerifyPart extends Part {
  /** Where the second page puts the conclusion. */
  result: HTMLElement;
  /** Takes a ko-threat allowance still being typed, or shows what is wrong with it. Whether there
   *  was one: it changes what the shown proof was made for, so the press that brought it here does
   *  no more. */
  settle(): boolean;
  /** The page shown for `s` has no verification: a valid allowance still being typed is taken,
   *  another is dropped with its field. */
  leave(s: TsumegoSessionView): void;
}

let made: VerifyPart | undefined;
export const verifyPart = (): VerifyPart => (made ??= make());

/** Mounted once, so the keyboard and drafts stay where they are across board updates. */
function make(): VerifyPart {
  let shown: TsumegoTargetView | null = null;
  /** The target the press on `button` was made for, while the board still shows it. */
  function current(button: HTMLButtonElement): TsumegoTargetView | null {
    const latest = state.view?.tsumego?.target;
    return shown && latest?.version === shown.version && latest.proof?.task === shown.proof?.task
      && latest.proof?.status === shown.proof?.status && button.getAttribute("aria-disabled") !== "true" ? shown : null;
  }

  const line = (name: string, className: string) => {
    const e = text(className);
    e.dataset.name = `tsumego.target.${name}`;
    return e;
  };
  const summary = line("summary", "ts-target-summary");
  const rule = line("rule", "ts-note");
  const status = line("status", "ts-note warning");
  const hint = line("hint", "ts-note");
  const refusal = line("refusal", "ts-note warning");
  const readout = box("ts-target-readout", summary, rule, status, hint, refusal);
  readout.setAttribute("role", "status");

  /** The control the keyboard goes on to when 选棋块 begins or ends from the panel. */
  let follow = "";
  function pick(button: HTMLButtonElement, picking: boolean, next: string): void {
    const target = current(button);
    if (!target || target.picking === picking) return;
    follow = next;
    void send({ op: "PickTarget", picking, version: target.version });
  }
  const choose = segment("tsumego.target.pick", "", () => pick(choose, true, "tsumego.target.cancel"));
  // Escape in the panel's own window presses this key (tool.ts).
  const done = segment("tsumego.target.cancel", product("tsumegoTargetDone"), () => pick(done, false, "tsumego.target.pick"));
  done.classList.add("ts-primary");
  const chooseCap = capsule("tsumego.target.chooseCap", "", choose);
  const doneCap = capsule("tsumego.target.doneCap", "", done);

  const proofStatus = text("ts-proof-status");
  proofStatus.dataset.name = "tsumego.proof.status";
  proofStatus.setAttribute("role", "status");
  const progress = text("ts-label");
  progress.dataset.name = "tsumego.proof.progress";
  const running = box("ts-proof-readout", proofStatus, progress);

  // ---- the calculation limit
  /** The user's choice for the next search, and for the shown one when it was made on it. */
  let chosen: ProofLimit = 1_000_000;
  let override: ProofLimit | null = null;
  let nextLimit: number = chosen;
  const limitButtons = PROOF_LIMITS.map((limit) => {
    const button = segment(`tsumego.proof.limit.${limit}`, product("tsumegoProofLimitValue", limit), () => {
      if (!current(button)) return;
      chosen = override = limit;
      shell.repaint();
    });
    return button;
  });
  const limits = capsule("tsumego.proof.limit", product("tsumegoProofNextLimit"), caption(product("tsumegoProofNextLimit")), ...limitButtons);

  // ---- the ko-threat allowance
  let threatsPending = false;
  const threatHint = text("ts-note", product("tsumegoProofThreatHint"));
  threatHint.id = "tsumegoProofThreatHint";
  const range = text("ts-note warning", product("tsumegoProofThreatRange"));
  range.id = "tsumegoProofThreatRange";
  range.setAttribute("role", "status");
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
    input.addEventListener("change", () => void applyThreats());
    input.addEventListener("keydown", (e) => {
      if (e.key !== "Enter" || e.isComposing) return;
      e.preventDefault();
      void applyThreats();
    });
    const group = caption(label);
    group.append(stepper(input));
    const mark = (invalid: boolean) => {
      input.classList.toggle("invalid", invalid);
      input.setAttribute("aria-invalid", String(invalid));
    };
    /** The typed allowance; null when it is none. */
    const typed = () => {
      const raw = input.value.trim();
      return /^[0-9]$/.test(raw) ? Number(raw) : null;
    };
    return {
      el: capsule(`${input.dataset.key}.field`, "", group),
      key: input.dataset.key,
      invalid: () => input.classList.contains("invalid"),
      differs: (value: number) => input.value.trim() !== String(value),
      typed,
      /** As `typed`, and marks the field when it is none. */
      read(): number | null {
        const value = typed();
        mark(value === null);
        return value;
      },
      show(value: number, reset: boolean) {
        input.readOnly = threatsPending;
        if (reset) {
          mark(false);
          shell.settled(input);
        }
        if (reset || (document.activeElement !== input && !shell.typing(input) && !input.classList.contains("invalid"))) {
          if (input.value !== String(value)) input.value = String(value);
        }
      },
    };
  }
  const blackThreats = threatField("black", product("tsumegoProofThreatBlack"));
  const whiteThreats = threatField("white", product("tsumegoProofThreatWhite"));

  async function applyThreats(told = false): Promise<void> {
    const target = shown;
    if (!target?.color || threatsPending) return;
    const black = blackThreats.read();
    const white = whiteThreats.read();
    if (black !== null && white !== null) await takeThreats(target, black, white, told);
    shell.repaint();
  }
  /** With `told` the panel says that the result went, for a press that was made for another end. */
  async function takeThreats(target: TsumegoTargetView, black: number, white: number, told: boolean): Promise<void> {
    if (black === target.black_threats && white === target.white_threats) return;
    threatsPending = true;
    shell.repaint();
    try {
      const r = await send({ op: "SetProofThreats", version: target.version, black, white });
      if (told && r?.type === "Done") ui.note = { key: "tsumegoProofThreatsTaken", args: [black, white] };
    } finally {
      threatsPending = false;
    }
  }
  // Buttons keep the field's focus, so a press may come before its change.
  function settle(): boolean {
    if (threatsPending) return true;
    if (!shown?.color || (!blackThreats.differs(shown.black_threats) && !whiteThreats.differs(shown.white_threats))) return false;
    void applyThreats(!!shown.proof);
    const wrong = [blackThreats, whiteThreats].find((field) => field.invalid());
    if (wrong) shell.focus(wrong.key!);
    return true;
  }
  function leave({ target }: TsumegoSessionView): void {
    const black = blackThreats.typed();
    const white = whiteThreats.typed();
    const same = !!target?.color && target.version === shown?.version;
    const changed = same && (black !== target.black_threats || white !== target.white_threats);
    shown = target;
    if (!target) return;
    blackThreats.show(target.black_threats, true);
    whiteThreats.show(target.white_threats, true);
    // A repaint comes back here: only a change may ask for one.
    if (changed && !threatsPending && black !== null && white !== null) void takeThreats(target, black, white, !!target.proof).then(shell.repaint);
  }

  // ---- 回看证明
  function browse(button: HTMLButtonElement, path: number[] | null): void {
    const target = current(button);
    if (target?.proof) void send({ op: "BrowseProof", version: target.version, task: target.proof.task, path });
  }
  const review = segment("tsumego.proof.review", "", () => browse(review, shown?.proof?.branch ? null : []));
  const back = segment("tsumego.proof.back", product("tsumegoProofBack"), () => {
    const path = shown?.proof?.branch?.path;
    if (path?.length) browse(back, path.slice(0, -1));
  });
  const reviewCap = capsule("tsumego.proof.reviewControls", "", review, back);
  const preview = box("ts-proof-preview");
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
    const moves = box("ts-proof-actions", ...branch.choices.map((step, i) => {
      const button = segment(`tsumego.proof.choice.${i}`, label(step), () => {
        if (previewKey === next) browse(button, [...branch.path, i]);
      });
      return capsule(`tsumego.proof.edge.${i}`, "", button);
    }));
    preview.replaceChildren(branch.trail.map(label).join(" → "), text("ts-proof-status", product(`tsumegoProof${branch.kind}`)), moves);
  }

  // ---- start, stop, deepen, continue, or the trial of the browsed branch
  let proofPending = false;
  const action = segment("tsumego.proof.action", "", async () => {
    const target = current(action);
    const act = target && proofAction(target);
    if (!act || proofPending) return;
    const { version, proof } = target;
    const task = proof?.task ?? "";
    let command: TsumegoCommand;
    if (act.op === "StopProof") command = { op: act.op, version, task };
    else if (settle()) return;
    else if (act.op === "TryBranch") command = { op: act.op, version, task, path: act.path };
    else command = { op: "StartProof", version, task, limit: nextLimit };
    proofPending = true;
    shell.repaint();
    try {
      await send(command);
    } finally {
      proofPending = false;
      shell.repaint();
    }
  });
  action.dataset.name = "tsumego.proof.action";
  const actionCap = capsule("tsumego.proof.controls", "", action);

  const conditions = text("ts-note", product("tsumegoProofConditions"));
  const result = box("ts-verify-result");
  const settings = box("ts-proof-settings", box("ts-group", blackThreats.el, whiteThreats.el), range, threatHint, limits, conditions);
  const proofEl = box("ts-proof", running, box("ts-group", chooseCap, doneCap, actionCap, reviewCap), preview, settings);
  proofEl.dataset.name = "tsumego.proof";
  const el = box("ts-target", readout, result, proofEl);
  el.dataset.name = "tsumego.target";

  return {
    el: section(product("tsumegoVerify"), el),
    result,
    settle,
    leave,
    show(s): void {
      const before = shown;
      const target = shown = s.target;
      if (before?.version !== target?.version || before?.proof?.task !== target?.proof?.task) override = null;
      if (!target) return;
      const { picking, color, status: standing, proof, black_threats: black, white_threats: white } = target;
      const count = target.anchors.length;
      const selected = standing === "Ready" && count > 0;
      const marked = count > 0 && standing !== "Outside";

      setText(summary, marked ? product("tsumegoTargetSummary", product(color === "Black" ? "tsumegoTargetBlack" : "tsumegoTargetWhite"), count, target.stones.length)
        : standing === "Ready" && !picking ? product("tsumegoTargetNone") : "");
      setText(rule, selected && count > 1 ? product("tsumegoTargetMultiple") : "");
      setText(status, standing === "Ready" ? "" : product(`tsumegoTarget${standing}`));
      setText(hint, picking ? product("tsumegoTargetPick") : "");
      setText(refusal, picking && refused?.version === target.version ? product(refused.reason === "Wall" ? "tsumegoTargetWall"
        : refused.reason === "OtherColorHidden" ? "tsumegoTargetOtherColorHidden"
        : standing === "Ready" ? "tsumegoTargetOtherColor" : "tsumegoTargetOtherColorAway") : "");
      setText(choose, product(color ? "tsumegoTargetChange" : "tsumegoTargetSelect"));
      greyed(choose, standing === "Outside");
      greyed(done, !picking);
      chooseCap.hidden = picking;
      doneCap.hidden = !picking;
      if (before && before.picking !== picking) {
        if (follow === (picking ? "tsumego.target.cancel" : "tsumego.target.pick")) shell.focus(follow);
        follow = "";
      }

      const searching = proof?.status === "Running";
      const outcome = proofResult(target);
      const proved = outcome?.proved ?? false;
      const branch = openBranch(target);
      const act = proofAction(target);
      running.hidden = !searching;
      setText(proofStatus, searching ? product("tsumegoProofRunning") : "");
      // The node count is the second page's alone.
      setText(progress, searching && ui.second ? product("tsumegoProofProgress", proof.used, proof.limit) : "");
      reviewCap.hidden = !proved || picking;
      setText(review, product(branch ? "tsumegoProofClose" : "tsumegoProofReview"));
      back.hidden = !branch?.path.length;
      preview.hidden = !branch;
      const { key, name } = pointNames(s.board_size);
      if (branch) showBranch(branch, name, `${key}:${proof!.task}`);

      settings.hidden = !selected;
      // The conclusion on the same page says it.
      conditions.hidden = !!outcome;
      const last = proof?.limit ?? chosen;
      const exhausted = proof?.status === "Nodes" || proof?.status === "Depth";
      nextLimit = override ?? (exhausted ? PROOF_LIMITS.find((limit) => limit > last) ?? last : last);
      limitButtons.forEach((button, i) => {
        setOn(button, PROOF_LIMITS[i] === nextLimit);
        greyed(button, searching || proofPending);
      });
      const reset = before?.version !== target.version;
      blackThreats.show(black, reset);
      whiteThreats.show(white, reset);
      range.hidden = !blackThreats.invalid() && !whiteThreats.invalid();
      threatHint.hidden = !black && !white;

      actionCap.hidden = !act;
      setText(action, act?.op === "TryBranch" ? product("tsumegoProofTrial", name(act.point))
        : act?.op === "StopProof" ? product("tsumegoProofStop")
        : exhausted && nextLimit > last ? product("tsumegoProofDeepen", nextLimit)
        : proof?.status === "Nodes" || proof?.status === "Stopped" ? product("tsumegoProofContinue")
        : product(proof ? "tsumegoProofRestart" : "tsumegoProofStart"));
      action.classList.toggle("ts-primary", !searching && !picking);
      greyed(action, proofPending || threatsPending);
    },
  };
}
