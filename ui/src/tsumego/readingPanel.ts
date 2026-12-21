import { run, shownRecord, state } from "../app";
import type { Point, ReadingEnd, ReadingRanking, ReadingStatus, TsumegoSessionView } from "../contract/generated";
import { options } from "../dialogs";
import { product } from "../i18n";
import { frameCoordinate } from "../workbench/paint";
import { readingAction, readingActionKey, readingChoices, readingPreviewBlocked } from "./reading";
import { readingChoiceText } from "./readingText";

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
    if (pending || !reading || action.getAttribute("aria-disabled") === "true") return;
    const op = readingAction(reading.status);
    if (!op || action.dataset.action !== readingActionKey(reading.version, op)) return;
    pending = true;
    repaint();
    try {
      if (op === "StopReading") {
        await run({ type: "Tsumego", op: { op, version: reading.version } });
      } else {
        const record = shownRecord();
        if (reading.remote && (await options(product("readingConsentTitle"), product("readingConsentBody", reading.source), [
          [product("readingConsentSend"), "tsumego.reading.confirm"], [product("cancel"), "tsumego.reading.cancel"],
        ], 1)) !== 0) return;
        const latest = state.view?.tsumego?.reading;
        if (latest?.version === reading.version && latest.remote === reading.remote && latest.source === reading.source && readingAction(latest.status) === op) {
          await run({ type: "Tsumego", op: { op, version: reading.version, confirmed: reading.remote } }, record);
        }
      }
    } finally {
      pending = false;
      repaint();
    }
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
    if (trial.dataset.action === readingActionKey(version, "TryReading", point)) void run({ type: "Tsumego", op: { op: "TryReading", version, point } });
  });
  preview.append(sequence, end, cap(trial));
  const controls = document.createElement("div");
  controls.className = "ts-reading-context";
  controls.append(cap(action), skipCap, status, visits);
  el.append(context, controls, changed, limit, whole, ranking, pass, blocked, list, preview);

  const buttons = new Map<string, HTMLButtonElement>();
  return {
    el,
    show(s: TsumegoSessionView): void {
      const reading = s.reading;
      el.hidden = !reading;
      if (!reading) return;
      const op = readingAction(reading.status);
      const locked = readingPreviewBlocked(s);
      const { width, height } = s.board_size;
      const style = state.view?.settings.display.coordinateStyle ?? "Normal";
      const coord = (p: Point) => frameCoordinate(p, style, width, height);
      text(turn, product(reading.toPlay === "Black" ? "tsumegoTargetBlackTurn" : "tsumegoTargetWhiteTurn"));
      visibleText(range, reading.from && reading.to ? product("readingRange", coord(reading.from), coord(reading.to)) : "");
      visibleText(source, reading.source ? product(reading.remote ? "readingRemote" : "readingSource", reading.source) : "");
      text(status, product(STATUS[reading.status]));
      visibleText(visits, reading.visits ? product("readingVisits", reading.visits) : "");
      limit.hidden = !reading.from || !reading.to;
      whole.hidden = !(reading.from?.x === 0 && reading.from.y === 0 && reading.to?.x === width - 1 && reading.to.y === height - 1);
      visibleText(ranking, reading.ranking === "Ordinary" ? "" : product(RANKING[reading.ranking]));
      pass.hidden = !reading.pass;
      blocked.hidden = !locked || (!reading.candidates.length && !reading.selected);
      const importReading = state.view?.importReading;
      text(action, product(op === "StopReading" ? "readingStop" : op === null || (reading.status === "Idle" && !importReading?.changed) ? "readingTitle" : "readingAgain"));
      action.dataset.action = op && !pending ? readingActionKey(reading.version, op) : "";
      skipCap.hidden = !importReading?.canSkip;
      skip.dataset.action = importReading?.canSkip ? readingActionKey(importReading.version, "SkipImportReading") : "";
      changed.hidden = !importReading?.changed;
      disabled(action, !op || pending);

      const active = document.activeElement;
      const kept = new Set<string>();
      let next = list.firstChild;
      for (const choice of readingChoices(reading)) {
        const point = choice.move.point;
        const key = `tsumego.reading.select.${point.x}.${point.y}`;
        let button = buttons.get(key);
        if (!button) {
          button = segment(key, "", () => {
            const session = state.view?.tsumego;
            const latest = session?.reading;
            if (!session || !latest || readingPreviewBlocked(session) || !buttons.has(key)) return;
            const { version } = latest;
            if (buttons.get(key)?.dataset.action === readingActionKey(version, "SelectReading", point)) {
              void run({ type: "Tsumego", op: { op: "SelectReading", version, point } });
            }
          });
          buttons.set(key, button);
        }
        kept.add(key);
        button.dataset.action = locked ? "" : readingActionKey(reading.version, "SelectReading", point);
        text(button, readingChoiceText(choice, coord(point)));
        button.classList.toggle("on", choice.selected);
        button.setAttribute("aria-pressed", String(choice.selected));
        disabled(button, locked);
        if (button !== next) list.insertBefore(button, next);
        next = button.nextSibling;
      }
      for (const [key, button] of buttons) {
        if (kept.has(key)) continue;
        button.remove();
        buttons.delete(key);
      }
      if (active instanceof HTMLButtonElement && active !== document.activeElement && list.contains(active)) active.focus({ preventScroll: true });
      list.hidden = buttons.size === 0;

      const move = reading.selected;
      preview.hidden = locked || !move;
      trial.dataset.action = !locked && move ? readingActionKey(reading.version, "TryReading", move.point) : "";
      if (!preview.hidden && move) {
        visibleText(sequence, move.pv.length ? product("readingLine", move.pv.length, move.pv.map(coord).join(" → ")) : "");
        text(end, product(END[move.end]));
        text(trial, product("readingTry", coord(move.point)));
      }
    },
  };
}
