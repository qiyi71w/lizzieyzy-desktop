// 验证死活: the groups chosen on the board, the search on this computer with its limits, and the
// proof browsed and tried. It runs beside the engine and needs none. One set of controls stands on
// whichever page shows it.
import { state } from "../app";
import type { Point, ProofBranch, ProofStep, TsumegoCommand, TsumegoTargetRefusal, TsumegoTargetView } from "../contract/generated";
import { stepper } from "../design/stepper";
import { product } from "../i18n";
import { proofResult } from "./model";
import { box, capsule, caption, greyed, type Part, pointNames, section, segment, send, setOn, setText, shell, text } from "./parts";

const PROOF_LIMITS = [10_000, 100_000, 1_000_000] as const;
type ProofLimit = typeof PROOF_LIMITS[number];

/** Why the last click of 选棋块 changed nothing, while the selection it was made on stands. */
let refused: { reason: TsumegoTargetRefusal; version: string } | null = null;

/** 选棋块: a click on the board at `point`. */
export async function clickTarget(point: Point): Promise<void> {
  const version = state.view?.tsumego?.target?.version;
  if (!version) return;
  const r = await send({ op: "SelectTarget", point, version });
  refused = r?.type === "TsumegoTargetRefused" ? { reason: r.reason, version } : null;
  shell.repaint();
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
  /** Takes a ko-threat allowance still being typed. Whether there was one: it changes what the
   *  shown proof was made for, so the press that brought it here does no more. */
  settle(): boolean;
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
    return {
      el: capsule(`${input.dataset.key}.field`, "", group),
      invalid: () => input.classList.contains("invalid"),
      differs: (value: number) => input.value.trim() !== String(value),
      /** The typed allowance; null, marked, when it is none. */
      read(): number | null {
        const raw = input.value.trim();
        const valid = /^[0-9]$/.test(raw);
        mark(!valid);
        return valid ? Number(raw) : null;
      },
      show(value: number, reset: boolean) {
        input.readOnly = threatsPending;
        if (reset) mark(false);
        if (reset || (document.activeElement !== input && !shell.typing(input) && !input.classList.contains("invalid"))) {
          if (input.value !== String(value)) input.value = String(value);
        }
      },
    };
  }
  const blackThreats = threatField("black", product("tsumegoProofThreatBlack"));
  const whiteThreats = threatField("white", product("tsumegoProofThreatWhite"));

  async function applyThreats(): Promise<void> {
    const target = shown;
    if (!target?.color || threatsPending) return;
    const black = blackThreats.read();
    const white = whiteThreats.read();
    if (black !== null && white !== null && (black !== target.black_threats || white !== target.white_threats)) {
      threatsPending = true;
      shell.repaint();
      try {
        await send({ op: "SetProofThreats", version: target.version, black, white });
      } finally {
        threatsPending = false;
      }
    }
    shell.repaint();
  }
  // Buttons keep the field's focus, so a press may come before its change.
  function settle(): boolean {
    if (threatsPending) return true;
    if (!shown?.color || (!blackThreats.differs(shown.black_threats) && !whiteThreats.differs(shown.white_threats))) return false;
    void applyThreats();
    return true;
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
    if (!target || proofPending) return;
    const { version, proof } = target;
    const task = proof?.task ?? "";
    let command: TsumegoCommand;
    if (proof?.status === "Running") command = { op: "StopProof", version, task };
    else if (settle()) return;
    else if (!proof?.branch) command = { op: "StartProof", version, task, limit: nextLimit };
    else if (proof.branch.trial) command = { op: "TryBranch", version, task, path: proof.branch.path };
    else return;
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
    show(s): void {
      const before = shown;
      const target = shown = s.target;
      if (before?.version !== target?.version || before?.proof?.task !== target?.proof?.task) override = null;
      if (!target) return;
      const { picking, color, status: standing, proof, black_threats: black, white_threats: white } = target;
      const count = target.anchors.length;
      const selected = standing === "Ready" && count > 0;

      setText(summary, selected ? product("tsumegoTargetSummary", product(color === "Black" ? "tsumegoTargetBlack" : "tsumegoTargetWhite"), count, target.stones.length)
        : standing === "Ready" && !picking ? product("tsumegoTargetNone") : "");
      setText(rule, selected && count > 1 ? product("tsumegoTargetMultiple") : "");
      setText(status, standing === "Ready" ? "" : product(`tsumegoTarget${standing}`));
      setText(hint, picking ? product("tsumegoTargetPick") : "");
      setText(refusal, picking && refused?.version === target.version ? product(refused.reason === "Wall" ? "tsumegoTargetWall" : "tsumegoTargetOtherColor") : "");
      setText(choose, product(selected ? "tsumegoTargetChange" : "tsumegoTargetSelect"));
      greyed(choose, standing === "Outside");
      greyed(done, !picking);
      chooseCap.hidden = picking;
      doneCap.hidden = !picking;
      if (before && before.picking !== picking) {
        if (follow === (picking ? "tsumego.target.cancel" : "tsumego.target.pick")) shell.focus(follow);
        follow = "";
      }

      const searching = proof?.status === "Running";
      const proved = proofResult(target)?.proved ?? false;
      const branch = picking ? null : proof?.branch;
      running.hidden = !searching;
      setText(proofStatus, searching ? product("tsumegoProofRunning") : "");
      setText(progress, searching ? product("tsumegoProofProgress", proof.used, proof.limit) : "");
      reviewCap.hidden = !proved || picking;
      setText(review, product(branch ? "tsumegoProofClose" : "tsumegoProofReview"));
      back.hidden = !branch?.path.length;
      preview.hidden = !branch;
      let trial = "";
      if (branch) {
        const { key, name } = pointNames(s.board_size);
        showBranch(branch, name, `${key}:${proof!.task}`);
        if (branch.trial) trial = name(branch.trial);
      }

      settings.hidden = !selected;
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

      actionCap.hidden = !selected || (proved && !trial);
      setText(action, trial ? product("tsumegoProofTrial", trial)
        : searching ? product("tsumegoProofStop")
        : exhausted && nextLimit > last ? product("tsumegoProofDeepen", nextLimit)
        : proof?.status === "Nodes" || proof?.status === "Stopped" ? product("tsumegoProofContinue")
        : product(proof ? "tsumegoProofRestart" : "tsumegoProofStart"));
      action.classList.toggle("ts-primary", !searching && !picking);
      greyed(action, proofPending || threatsPending);
    },
  };
}
