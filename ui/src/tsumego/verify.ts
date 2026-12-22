// The verification of the target groups on this computer: choosing them, the search and its limits,
// the proof browsed and tried. It runs beside the engine and needs none.
import { state } from "../app";
import type { Point, ProofBranch, ProofStep, TsumegoCommand, TsumegoProofStatus, TsumegoSessionView, TsumegoTargetView } from "../contract/generated";
import { icon } from "../design/icons";
import { stepper } from "../design/stepper";
import { product } from "../i18n";
import { capsule, caption, greyed, type Part, pointNames, section, segment, send, setOn, setText, shell } from "./parts";

export const PROOF_STATUS: Record<TsumegoProofStatus, string> = {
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

export function verifySection(): Part {
  const block = targetBlock();
  const el = section(product("tsumegoVerify"), block.el);
  return { el, show: block.show };
}

/** Mounted once, so the keyboard and drafts stay where they are across board updates. */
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
  const liberties = line("liberties", "ts-label");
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
  progress.className = "ts-label";
  progress.dataset.name = "tsumego.proof.progress";
  proofReadout.append(proofStatus, progress);
  const finding = (name: string) => {
    const line = document.createElement("span");
    line.className = "ts-label";
    line.dataset.name = `tsumego.proof.${name}`;
    line.setAttribute("role", "status");
    return line;
  };
  const threatFirst = finding("threatFirst");
  const snapback = finding("snapback");
  const conditions = document.createElement("span");
  conditions.className = "ts-label";
  conditions.id = "tsumegoProofConditions";
  conditions.dataset.name = "tsumego.proof.conditions";
  const threatCounts = document.createElement("span");
  threatCounts.className = "ts-label";
  threatCounts.id = "tsumegoProofThreatCounts";
  threatCounts.dataset.name = "tsumego.proof.threatCounts";
  threatCounts.setAttribute("role", "status");

  const threatHint = document.createElement("span");
  threatHint.className = "ts-label";
  threatHint.id = "tsumegoProofThreatHint";
  threatHint.textContent = product("tsumegoProofThreatHint");
  const threatSettings = document.createElement("div");
  threatSettings.className = "ts-proof-threats";
  threatSettings.id = "tsumegoProofThreatSettings";
  let advancedOpen = false;
  let threatsPending = false;
  const toggleAdvanced = segment("tsumego.proof.threatSettings", product("tsumegoProofAdvanced"), () => {
    advancedOpen = !advancedOpen;
    shell.repaint();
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
      shell.repaint();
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
        shell.repaint();
        return;
      }
      const value = Number(raw);
      const black = side === "black" ? value : target.black_threats;
      const white = side === "white" ? value : target.white_threats;
      if (black !== target.black_threats || white !== target.white_threats) {
        threatsPending = true;
        shell.repaint();
        await send({ op: "SetProofThreats", version: target.version, black, white });
        threatsPending = false;
      }
      const latest = state.view?.tsumego?.target;
      if (latest) input.value = String(side === "black" ? latest.black_threats : latest.white_threats);
      shell.repaint();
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
        if (reset || (document.activeElement !== input && !shell.typing(input) && !input.classList.contains("invalid"))) {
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
    shell.repaint();
    try {
      await send(command);
    } finally {
      proofPending = false;
      shell.repaint();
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
        const { key, name: coord } = pointNames(s.board_size);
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
      proofAction.classList.toggle("ts-primary", !running);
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
