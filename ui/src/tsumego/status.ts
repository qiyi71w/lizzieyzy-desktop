// The engine's name and state with 开始／停止, the first line of 试下 and of 局部研究. While an engine is
// there its states follow one another by themselves: the line has the room of the longest, and what
// stands below it does not move.
import { run, state } from "../app";
import type { TsumegoAnalysis } from "../contract/generated";
import { icon } from "../design/icons";
import { product } from "../i18n";
import { openEngineSettings } from "../setup/dialog";
import { box, capsule, greyed, type Part, segment, setText, text } from "./parts";

/** Each state in a word or two; why nothing is analysed stands where the moves would be. */
const STATES: Record<TsumegoAnalysis, string> = {
  Running: "tsumegoRunning",
  Stopped: "tsumegoStopped",
  Limit: "tsumegoLimit",
  Starting: "tsumegoStarting",
  NoEngine: "tsumegoNoEngine",
  Failed: "tsumegoFailed",
  Rejected: "tsumegoIdle",
  Unsuitable: "tsumegoIdle",
  Rules: "tsumegoIdle",
  Unrestricted: "tsumegoIdle",
  NoMoves: "tsumegoIdle",
  Busy: "tsumegoIdle",
};

/** The states 开始／停止 changes; the others need another engine, other rules or another position. */
const SWITCHABLE: Partial<Record<TsumegoAnalysis, true>> = { Running: true, Stopped: true, Limit: true, Starting: true, NoEngine: true, Failed: true };

/** The states an engine takes one after another in one position. */
const TURNS: TsumegoAnalysis[] = ["Running", "Stopped", "Limit", "Starting"];

/** Never seen or read out: only takes its room. */
function unseen(el: HTMLElement): HTMLElement {
  el.classList.add("ts-unseen");
  el.setAttribute("aria-hidden", "true");
  return el;
}

export function statusLine(): Part {
  const engine = text("ts-engine");
  engine.dataset.name = "tsumego.engine";
  const status = text("ts-state");
  status.dataset.name = "tsumego.analysis.status";
  const names: HTMLElement[] = [];
  const lines = TURNS.map((turn) => {
    const name = text("ts-engine");
    names.push(name);
    return unseen(box("ts-status-line", name, text("ts-state", product(STATES[turn]))));
  });
  const readout = box("ts-status-text", text("ts-dot"), box("ts-status-line", engine, status), ...lines);
  readout.setAttribute("role", "status");
  const label = text("");
  const toggle = segment("tsumego.analysis", "", async () => {
    const analysis = state.view?.tsumego?.analysis;
    if (!analysis || !SWITCHABLE[analysis]) return;
    const r = await run({ type: "ToggleAnalysis" });
    // No engine starts by default: one is chosen or added there.
    if (r?.type === "Unchanged" && (analysis === "NoEngine" || analysis === "Failed")) await openEngineSettings("engines");
  });
  let glyph = "";
  toggle.append(label);
  const words = ([["play", "tsumegoStart"], ["pause", "tsumegoStop"]] as const).map(([glyph, word]) => unseen(box("tb-pill", icon(glyph), text("", product(word)))));
  const el = box("ts-status", readout, capsule("tsumego.analysis.controls", "", toggle, ...words));
  el.dataset.name = "tsumego.analysis";
  return {
    el,
    show({ analysis }) {
      el.hidden = analysis === null;
      if (!analysis) return;
      const off = analysis === "NoEngine" || analysis === "Failed";
      const stopped = analysis === "Stopped" || analysis === "Limit" || !!state.view?.engine.paused;
      el.classList.toggle("live", analysis === "Running");
      const name = off ? "" : state.view?.engine.foreground?.name ?? "";
      setText(engine, name);
      for (const e of names) setText(e, name);
      const turns = TURNS.includes(analysis);
      for (const e of [...lines, ...words]) e.hidden = !turns;
      setText(status, product(STATES[analysis]));
      setText(label, product(off ? "tsumegoStartEngine" : stopped ? "tsumegoStart" : "tsumegoStop"));
      const next = off || stopped ? "play" : "pause";
      if (glyph !== next) {
        glyph = next;
        toggle.replaceChildren(icon(next), label);
      }
      greyed(toggle, !SWITCHABLE[analysis]);
    },
  };
}
