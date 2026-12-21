import { run, shownRecord, state } from "../app";
import type { Point, ReadingEnd, ReadingRanking, ReadingStatus, ReadingView, TsumegoSessionView } from "../contract/generated";
import { options } from "../dialogs";
import { product } from "../i18n";
import { frameCoordinate } from "../workbench/paint";
import { DEEP_VISITS, READING_VISITS, readingAction, readingActionKey, readingChoices, readingPreviewBlocked, readingReplyChoices, readingRequestKey, readingSelectionKey, readingStart, type ReadingChoice, type ReadingRequest } from "./reading";
import { readingChoiceText } from "./readingText";
import { currentToolConfirmation } from "./floating";

const STATUS: Record<ReadingStatus, string> = {
  Idle: "readingIdle", Busy: "readingBusy", Offline: "readingOffline", Unsupported: "readingUnsupported",
  NoMoves: "readingNoMoves", History: "readingHistory", Running: "readingRunning", Complete: "readingComplete",
  Stopped: "readingStopped", Failed: "readingFailed", Restoring: "readingRestoring", Outside: "readingOutside", Empty: "readingEmpty",
};
const RANKING: Record<Exclude<ReadingRanking, "Ordinary">, string> = {
  Target: "readingTarget", Multiple: "readingMultiple", Uncertain: "readingUncertain", Missing: "readingMissing",
};
const END: Record<ReadingEnd, string> = {
  Seven: "readingSeven", Short: "readingShort", Pass: "readingEndPass", Illegal: "readingIllegal", Outside: "readingEndOutside", Terminal: "readingTerminal",
};

export function readingBlock(segment: (key: string, text: string, act: () => void) => HTMLButtonElement, repaint: () => void) {
  const el = document.createElement("div");
  el.className = "ts-reading";
  el.dataset.name = "tsumego.reading";
  el.setAttribute("role", "group");
  el.setAttribute("aria-label", product("readingTitle"));
  const line = (name: string, className = "ts-note") => {
    const e = document.createElement("span");
    e.dataset.name = `tsumego.reading.${name}`;
    e.className = className;
    return e;
  };
  const text = (e: HTMLElement, value: string) => {
    if (e.textContent !== value) e.textContent = value;
  };
  const visibleText = (e: HTMLElement, value: string) => {
    text(e, value);
    e.hidden = !value;
  };
  const disabled = (button: HTMLButtonElement, off: boolean) => {
    button.classList.toggle("disabled", off);
    button.setAttribute("aria-disabled", String(off));
  };
  const cap = (button: HTMLButtonElement) => {
    const parent = document.createElement("span");
    parent.className = "tb-cap";
    parent.append(button);
    return parent;
  };
  const context = document.createElement("div");
  context.className = "ts-reading-context";
  const turn = line("turn", "ts-badge");
  const range = line("range");
  const source = line("source");
  context.append(turn, range, source);
  const status = line("status", "ts-reading-status");
  status.id = "tsumegoReadingStatus";
  status.setAttribute("role", "status");
  const visits = line("visits");
  const limit = line("limit");
  limit.textContent = product("readingLimit");
  const whole = line("whole");
  whole.textContent = product("readingWhole");
  const ranking = line("ranking");
  const pass = line("pass");
  pass.textContent = product("readingPass");
  const blocked = line("blocked");
  blocked.textContent = product("readingBlockedPreview");
  const list = document.createElement("div");
  list.className = "ts-reading-choices";
  list.dataset.name = "tsumego.reading.candidates";
  const preview = document.createElement("div");
  preview.className = "ts-reading-preview";
  preview.dataset.name = "tsumego.reading.preview";
  const sequence = line("sequence");
  const end = line("end");
  let pending = false;
  const action = segment("tsumego.reading.action", product("readingTitle"), () => void act());
  action.classList.add("ts-reading-primary");
  action.setAttribute("aria-describedby", status.id);
  async function act(): Promise<void> {
    const reading = state.view?.tsumego?.reading;
    if (!reading || pending) return;
    if (readingAction(reading.status) !== "StopReading") return request(action, { op: "ReadPosition" });
    if (action.dataset.action !== readingActionKey(reading.version, "StopReading")) return;
    await whilePending(() => run({ type: "Tsumego", op: { op: "StopReading", version: reading.version } }));
  }

  async function whilePending(send: () => Promise<unknown>): Promise<void> {
    pending = true;
    repaint();
    try {
      await send();
    } finally {
      pending = false;
      repaint();
    }
  }

  function coordinate(s: TsumegoSessionView, p: Point): string {
    const { width, height } = s.board_size;
    return frameCoordinate(p, state.view?.settings.display.coordinateStyle ?? "Normal", width, height);
  }

  function startText(s: TsumegoSessionView, first?: Point): string {
    return first ? product("readingAfterFirst", coordinate(s, first)) : product("readingCurrent");
  }

  async function request(button: HTMLButtonElement, op: ReadingRequest): Promise<void> {
    const session = state.view?.tsumego;
    const reading = session?.reading;
    if (!session || !reading || pending || readingPreviewBlocked(session)) return;
    const key = readingRequestKey(reading, op);
    if (!key || button.dataset.action !== key) return;
    const record = shownRecord();
    const current = currentToolConfirmation();
    const visits = op.op === "DeepRead" ? op.visits : READING_VISITS;
    const start = startText(session, readingStart(op) ? reading.selected?.point : undefined);
    const label = op.op === "DeepRead" ? "readingConsentDeep" : op.op === "ReadReplies" ? "readingConsentReplies" : "readingConsentSend";
    await whilePending(async () => {
      if (reading.remote && (await options(product("readingConsentTitle"), product("readingConsentBody", reading.source, start, product("readingVisitTarget", visits)), [
        [product(label), "tsumego.reading.confirm"], [product("cancel"), "tsumego.reading.cancel"],
      ], 1)) !== 0) return;
      const latest = state.view?.tsumego;
      if (!latest?.reading || readingPreviewBlocked(latest) || current?.() === false
        || latest.reading.remote !== reading.remote || latest.reading.source !== reading.source || readingRequestKey(latest.reading, op) !== key) return;
      await run({ type: "Tsumego", op: { ...op, version: reading.version, confirmed: reading.remote } }, record);
    });
  }

  const skip = segment("tsumego.importReading.skipCurrent", product("importReadingSkipCurrent"), () => {
    const reading = state.view?.importReading;
    if (reading?.canSkip && skip.dataset.action === readingActionKey(reading.version, "SkipImportReading")) {
      void run({ type: "Tsumego", op: { op: "SkipImportReading", version: reading.version } });
    }
  });
  const skipCap = cap(skip);
  const changed = line("importChanged");
  changed.setAttribute("role", "status");
  changed.textContent = product("importReadingChanged");

  const trial = segment("tsumego.reading.try", "", () => {
    const session = state.view?.tsumego;
    const reading = session?.reading;
    if (!session || !reading?.selected || readingPreviewBlocked(session)) return;
    const { version, selected: { point } } = reading;
    if (trial.dataset.action === readingSelectionKey(reading, "TryReading", point)) void run({ type: "Tsumego", op: { op: "TryReading", version, point } });
  });
  preview.append(sequence, end, cap(trial));

  const replyAction = segment("tsumego.reading.replies", product("readingReplies"), () => void request(replyAction, { op: "ReadReplies" }));
  replyAction.title = product("readingVisitTarget", READING_VISITS);
  const replyCap = cap(replyAction);
  const replyList = document.createElement("div");
  replyList.className = "ts-reading-choices";
  replyList.dataset.name = "tsumego.reading.replyChoices";
  const replies = line("replyTitle", "ts-reading-status");

  const deepToggle = segment("tsumego.reading.deepToggle", product("readingDeep"), () => {
    const reading = state.view?.tsumego?.reading;
    if (!reading || deepToggle.dataset.action !== readingActionKey(reading.version, `DeepOptions:${deepOpen}`)) return;
    deepOpen = !deepOpen;
    repaint();
  });
  const deep = document.createElement("div");
  deep.id = "tsumegoReadingDeep";
  deep.className = "ts-reading-deep";
  deepToggle.setAttribute("aria-controls", deep.id);
  let deepOpen = false;
  let deepVisits: number = DEEP_VISITS[0];
  const budgets = document.createElement("div");
  budgets.className = "tb-cap";
  budgets.setAttribute("role", "group");
  budgets.setAttribute("aria-label", product("readingVisitTargetLabel"));
  const visitLabel = line("deepVisits", "tb-label");
  visitLabel.textContent = product("readingVisitTargetLabel");
  const budgetButtons = DEEP_VISITS.map((budget) => {
    const button = segment(`tsumego.reading.budget.${budget}`, product("readingBudgetValue", budget), () => {
      const reading = state.view?.tsumego?.reading;
      if (!reading || !deepOpen || button.dataset.action !== readingActionKey(reading.version, `DeepBudget:${budget}`)) return;
      deepVisits = budget;
      repaint();
    });
    return button;
  });
  budgets.append(visitLabel, ...budgetButtons);
  const deepen = (afterFirst: boolean) => {
    const button = segment(`tsumego.reading.deep.${afterFirst ? "afterFirst" : "current"}`, "", () => {
      void request(button, { op: "DeepRead", visits: deepVisits, afterFirst });
    });
    return button;
  };
  const deepCurrent = deepen(false);
  const deepAfter = deepen(true);
  const deepStarts = document.createElement("div");
  deepStarts.className = "ts-reading-context";
  const deepAfterCap = cap(deepAfter);
  deepStarts.append(cap(deepCurrent), deepAfterCap);
  deep.append(budgets, deepStarts);

  const controls = document.createElement("div");
  controls.className = "ts-reading-context";
  controls.append(cap(action), skipCap, replyCap, cap(deepToggle));
  const report = document.createElement("div");
  report.className = "ts-reading-context";
  const query = line("start");
  const budget = line("budget");
  report.append(query, visits, budget);
  const head = document.createElement("div");
  head.className = "ts-reading-head";
  head.dataset.name = "tsumego.reading.context";
  head.append(context, status, report);
  el.append(controls, deep, changed, limit, whole, ranking, pass, blocked, list, replies, replyList, preview);

  function showChoices(list: HTMLDivElement, choices: ReadingChoice[], reading: ReadingView, coord: (p: Point) => string,
    locked: boolean, reply: boolean): void {
    const op = reply ? "SelectReply" : "SelectReading";
    let next = list.firstElementChild as HTMLButtonElement | null;
    for (const choice of choices) {
      const point = choice.move.point;
      const key = `tsumego.reading.${reply ? "reply" : "select"}.${point.x}.${point.y}`;
      let button = next?.dataset.key === key ? next : list.querySelector<HTMLButtonElement>(`[data-key="${key}"]`);
      if (!button) {
        const created = segment(key, "", () => {
          const session = state.view?.tsumego;
          const latest = session?.reading;
          if (!session || !latest || readingPreviewBlocked(session) || !list.contains(created)) return;
          const actionKey = readingSelectionKey(latest, op, point);
          if (actionKey && created.dataset.action === actionKey) void run({ type: "Tsumego", op: { op, version: latest.version, point } });
        });
        button = created;
      }
      button.dataset.action = locked ? "" : readingSelectionKey(reading, op, point);
      text(button, readingChoiceText(choice, coord(point), !reply));
      button.classList.toggle("on", choice.selected);
      button.setAttribute("aria-pressed", String(choice.selected));
      disabled(button, locked);
      if (button !== next) list.insertBefore(button, next);
      next = button.nextElementSibling as HTMLButtonElement | null;
    }
    while (next) {
      const stale = next;
      next = next.nextElementSibling as HTMLButtonElement | null;
      stale.remove();
    }
    list.hidden = choices.length === 0;
  }
  return {
    el,
    head,
    show(s: TsumegoSessionView): void {
      const reading = s.reading;
      head.hidden = el.hidden = !reading;
      if (!reading) return;
      const op = readingAction(reading.status);
      const locked = readingPreviewBlocked(s);
      const first = reading.selected?.point;
      const { width, height } = s.board_size;
      const coord = (p: Point) => coordinate(s, p);
      text(turn, product(reading.toPlay === "Black" ? "tsumegoTargetBlackTurn" : "tsumegoTargetWhiteTurn"));
      visibleText(range, reading.from && reading.to ? product("readingRange", coord(reading.from), coord(reading.to)) : "");
      visibleText(source, reading.source ? product(reading.remote ? "readingRemote" : "readingSource", reading.source) : "");
      text(status, product(STATUS[reading.status]));
      visibleText(visits, reading.visits ? product("readingVisits", reading.visits) : "");
      visibleText(budget, reading.budget ? product("readingVisitTarget", reading.budget) : "");
      visibleText(query, reading.budget && (!reading.afterFirst || first) ? startText(s, reading.afterFirst ? first : undefined) : "");
      report.hidden = !reading.visits && !reading.budget;
      limit.hidden = !reading.from || !reading.to;
      whole.hidden = !(reading.from?.x === 0 && reading.from.y === 0 && reading.to?.x === width - 1 && reading.to.y === height - 1);
      visibleText(ranking, reading.ranking === "Ordinary" ? "" : product(RANKING[reading.ranking]));
      pass.hidden = !reading.pass;
      blocked.hidden = !locked;
      const importReading = state.view?.importReading;
      text(action, product(op === "StopReading" ? "readingStop" : op === null || (reading.status === "Idle" && !importReading?.changed) ? "readingTitle" : "readingAgain"));
      action.title = op === "ReadPosition" ? product("readingVisitTarget", READING_VISITS) : "";
      const requestKey = (request: ReadingRequest) => pending || locked ? "" : readingRequestKey(reading, request);
      action.dataset.action = op === "StopReading" && !pending ? readingActionKey(reading.version, op) : requestKey({ op: "ReadPosition" });
      skipCap.hidden = !importReading?.canSkip;
      skip.dataset.action = importReading?.canSkip ? readingActionKey(importReading.version, "SkipImportReading") : "";
      changed.hidden = !importReading?.changed;
      disabled(action, !action.dataset.action);

      replyCap.hidden = !first;
      replyAction.dataset.action = requestKey({ op: "ReadReplies" });
      disabled(replyAction, !replyAction.dataset.action);
      deepToggle.dataset.action = readingActionKey(reading.version, `DeepOptions:${deepOpen}`);
      deepToggle.setAttribute("aria-expanded", String(deepOpen));
      deep.hidden = !deepOpen;
      budgetButtons.forEach((button, i) => {
        const visits = DEEP_VISITS[i];
        const selected = deepVisits === visits;
        button.classList.toggle("on", selected);
        button.setAttribute("aria-pressed", String(selected));
        button.dataset.action = deepOpen && op !== "StopReading" && !pending ? readingActionKey(reading.version, `DeepBudget:${visits}`) : "";
        disabled(button, !button.dataset.action);
      });
      const showDeep = (button: HTMLButtonElement, afterFirst: boolean) => {
        button.dataset.action = deepOpen ? requestKey({ op: "DeepRead", visits: deepVisits, afterFirst }) : "";
        disabled(button, !button.dataset.action);
      };
      text(deepCurrent, product("readingDeepCurrent"));
      text(deepAfter, first ? product("readingDeepAfter", coord(first)) : "");
      deepAfterCap.hidden = !first;
      showDeep(deepCurrent, false);
      showDeep(deepAfter, true);

      const active = document.activeElement;
      const inList = list.contains(active) || replyList.contains(active);
      showChoices(list, readingChoices(reading), reading, coord, locked, false);
      showChoices(replyList, readingReplyChoices(reading), reading, coord, locked, true);
      visibleText(replies, first && !replyList.hidden ? product("readingRepliesTo", coord(first)) : "");
      if (inList && active instanceof HTMLButtonElement && active !== document.activeElement) {
        const next = active.isConnected ? active : active.dataset.key?.startsWith("tsumego.reading.reply.") && first ? replyAction : action;
        next.focus({ preventScroll: true });
      }

      const move = reading.selected;
      preview.hidden = locked || !move;
      trial.dataset.action = !locked && move ? readingSelectionKey(reading, "TryReading", move.point) : "";
      if (!preview.hidden && move) {
        visibleText(sequence, move.pv.length ? product("readingLine", move.pv.length, move.pv.map(coord).join(" → ")) : "");
        text(end, product(END[move.end]));
        text(trial, product("readingTry", coord(move.point)));
      }
    },
  };
}
