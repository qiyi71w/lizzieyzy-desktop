// 局部研究 under the engine's line: its side to play, the areas the engine keeps to and for how many
// moves, the komi, and taking the areas' stones out as a problem of their own.
import { state } from "../app";
import { setStudyTool, studyToolLit } from "../analysis/region";
import type { Stone } from "../contract/generated";
import { stepper } from "../design/stepper";
import { product, t } from "../i18n";
import { balanceRefusal, MAX_STUDY_DEPTH, MAX_STUDY_KOMI, MIN_STUDY_DEPTH, readStudyDepth, readStudyKomi, STUDY_DEPTHS, studyKomiBadge, studyNotes } from "./model";
import { box, capsule, caption, change, choices, greyed, noteList, type Part, segment, send, setOn, setText, shell, text, ui, unseen } from "./parts";
import type { ProductMessage } from "./validation";

export interface StudyPage extends Part {
  /** Forgets numbers typed and refused: another session starts. */
  clear(): void;
}

/** 隔离为死活题: the stones of the areas (or a position a frame fits) become the problem, else the
 *  panel says to mark an area first. */
async function isolate(): Promise<void> {
  ui.note = null;
  const r = await send({ op: "IsolateProblem" });
  if (r?.type === "TsumegoStudyNeedsRegion") ui.note = { key: "tsumegoStudyNeedsRegion", args: [] };
  shell.repaint();
}

/** 局部研究 of the shown position, or 返回局部研究 from a problem: to the study that waits, else to one
 *  of the position the session began on. */
export async function toStudy(): Promise<void> {
  ui.note = null;
  await send({ op: "EnterLocalStudy" });
  shell.repaint();
}

/** A place as large as the largest of `room`, which stands there unseen: what takes its turns there
 *  moves nothing around it. */
function place(className: string, shown: HTMLElement[], room: HTMLElement[]): HTMLElement {
  const el = text(`ts-stack ${className}`);
  el.append(...shown, ...room.map(unseen));
  return el;
}

/** A study number field: `read` checks the typed text, `apply` sends a changed value; a refused
 *  text is marked with its reason and kept until changed. */
function numberField(key: string, label: string, read: (raw: string) => { ok: true; value: number } | { ok: false; note: ProductMessage }, apply: (value: number) => void) {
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
    shell.repaint();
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
    show(value: number) {
      if (document.activeElement !== input && !shell.typing(input) && !input.classList.contains("invalid")) input.value = String(value);
    },
    clear() {
      input.classList.remove("invalid");
      input.removeAttribute("aria-invalid");
    },
  };
}

export function studyPage(): StudyPage {
  const regionTool = segment("tsumego.regionTool", product("tsumegoRegionTool"), () => {
    setStudyTool(!studyToolLit());
    shell.repaint();
  }, product("tsumegoRegionToolTip"));
  const undoRegion = segment("tsumego.undoRegion", product("tsumegoUndoRegion"), () => void send({ op: "UndoStudyRegion" }));
  const clearRegions = segment("tsumego.clearRegions", product("tsumegoClearRegions"), () => void send({ op: "ClearStudyRegions" }));

  const depthName = product("tsumegoDepth");
  const depthCaption = caption(depthName);
  depthCaption.title = product("tsumegoDepthTip");
  const presets = STUDY_DEPTHS.map((value) => segment(`tsumego.depth.${value}`, String(value), () => {
    depth.clear();
    void send({ op: "SetStudyDepth", depth: value });
  }));
  const depth = numberField("tsumego.depth", product("tsumegoDepthCustom"), readStudyDepth, (value) => {
    if (value !== state.view?.tsumego?.study?.depth) void send({ op: "SetStudyDepth", depth: value });
  });
  for (const button of presets) button.dataset.replaces = depth.input.dataset.key!;
  depth.input.inputMode = "numeric";
  depth.input.min = String(MIN_STUDY_DEPTH);
  depth.input.max = String(MAX_STUDY_DEPTH);
  const depthField = document.createElement("span");
  depthField.className = "tb-group";
  depthField.append(stepper(depth.input));

  const komiName = product("tsumegoKomi");
  const komi = numberField("tsumego.studyKomiField", komiName, readStudyKomi, (value) => {
    if (value !== state.view?.tsumego?.study?.komi) void send({ op: "SetStudyKomi", komi: value });
  });
  komi.input.min = String(-MAX_STUDY_KOMI);
  komi.input.max = String(MAX_STUDY_KOMI);
  komi.input.step = "0.5";
  const komiGroup = caption(komiName);
  komiGroup.append(stepper(komi.input));
  // While 计算中 the press waits for the lead already asked for; greyed for the engine, the core
  // says why. The lead ends the wait by itself: the words and 取消 have their room before.
  const balance = segment("tsumego.balanceKomi", product("tsumegoBalanceKomi"), () => {
    if (!state.view?.tsumego?.study?.balancing) void send({ op: "BalanceKomi" });
  });
  const resetKomi = segment("tsumego.resetKomi", product("tsumegoResetKomi"), () => {
    if (!state.view?.tsumego?.study?.komi_locked) return;
    komi.clear();
    void send({ op: "ResetStudyKomi" });
  });
  resetKomi.dataset.replaces = komi.input.dataset.key!;
  const cancelBalance = capsule("tsumego.cancelCap", "",
    segment("tsumego.cancelBalance", product("tsumegoCancelBalance"), () => void send({ op: "CancelBalanceKomi" })));
  const word = (key: string) => text("tb-pill", product(key));
  const balancing = box("ts-group",
    capsule("tsumego.balanceCap", "",
      place("", [balance], ["tsumegoBalanceKomi", "tsumegoRebalance", "tsumegoBalancing"].map(word)), resetKomi),
    place("", [cancelBalance], [capsule("", "", word("tsumegoCancelBalance"))]));
  balancing.dataset.name = "tsumego.balancing";
  const locked = text("ts-badge");
  locked.dataset.name = "tsumego.studyKomi";

  const startToPlay = choices("tsumego.startToPlay", product("tsumegoStartToPlay"), [
    ["Black", t("TsumeGoFrame.rdoBlackToPlay")],
    ["White", t("TsumeGoFrame.rdoWhiteToPlay")],
  ], (color: Stone) => {
    if (color !== state.view?.tsumego?.study?.to_play) void change({ op: "FlipStudyToPlay" }, "tsumegoStudyRestarted");
  });
  startToPlay.el.title = product("tsumegoStartToPlayTip");
  const isolation = segment("tsumego.isolate", product("tsumegoIsolate"), () => void isolate(), product("tsumegoIsolateTip"));
  const notes = noteList("tsumego.studyNotes");
  const hint = noteList("tsumego.studyHint");

  const el = box("ts-page", box("ts-scroll", box("ts-section",
    notes.el,
    startToPlay.el,
    capsule("tsumego.regions", "", regionTool, undoRegion, clearRegions),
    hint.el,
    capsule("tsumego.depthCap", depthName, depthCaption, ...presets, depthField),
    capsule("tsumego.komiCap", "", komiGroup),
    balancing,
    place("", [locked], [text("ts-badge", product("tsumegoBalancedKomi", String(-MAX_STUDY_KOMI + 0.5), String(-MAX_STUDY_KOMI + 0.5)))]),
    capsule("tsumego.isolateCap", "", isolation))));

  return {
    el,
    show(s) {
      const { study } = s;
      if (!study) return;
      notes.show(studyNotes(s, study));
      hint.show(study.regions.length ? [] : [{ key: "tsumegoStudyHint", args: [] }]);
      setOn(regionTool, studyToolLit());
      // Greyed segments stay in the Tab order (aria-disabled) and do nothing when pressed.
      greyed(undoRegion, study.regions.length === 0);
      greyed(clearRegions, study.regions.length === 0);
      presets.forEach((b, i) => setOn(b, STUDY_DEPTHS[i] === study.depth));
      depth.show(study.depth);
      komi.show(study.komi);
      // Greyed with its reason: pressing it says why.
      const refusal = balanceRefusal(study);
      const busy = study.balancing;
      setText(balance, product(busy ? "tsumegoBalancing" : study.komi_locked ? "tsumegoRebalance" : "tsumegoBalanceKomi"));
      balance.title = refusal ? product(refusal) : product("tsumegoBalanceKomiTip");
      greyed(balance, !!refusal || busy);
      balance.setAttribute("aria-busy", String(busy));
      cancelBalance.hidden = !busy;
      greyed(resetKomi, !study.komi_locked);
      const badge = studyKomiBadge(study, s.origin_komi);
      setText(locked, badge ? product(badge.key, ...badge.args) : "");
      locked.hidden = !badge;
      startToPlay.set(study.to_play);
    },
    clear() {
      depth.clear();
      komi.clear();
    },
  };
}
