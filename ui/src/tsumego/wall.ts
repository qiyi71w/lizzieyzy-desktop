// 死活围墙 around the problem: 加围墙／去掉围墙 and the options it is built with, each with what went
// wrong beside it. The core keeps the moves through every change (`TsumegoTrailView.hidden`).
import { state } from "../app";
import type { TsumegoFrameSettings, TsumegoSessionView } from "../contract/generated";
import { stepper } from "../design/stepper";
import { product, t } from "../i18n";
import { autoAttacker, hiddenMoves, noRoom } from "./model";
import { box, capsule, caption, choices, noteList, type Part, section, segment, send, setOn, setText, shell, text, ui } from "./parts";
import { frameFailureMessage, type ProductMessage, validateWallDistance } from "./validation";

/** 墙面间距 as the field shows it: `null` when it shows the distance in use, a new distance, or why
 *  the typed text is no distance. */
type WallDraft = { ok: true; value: number | null } | { ok: false; note: ProductMessage };

export interface WallSection extends Part {
  /** Forgets what was typed and refused: another session starts. */
  clear(): void;
}

const SETTINGS = ["attacker", "koThreat", "wallDistance", "allowBoxOnly"] as const;

export function wallSection(): WallSection {
  const name = t("TsumeGoFrame.lblWallDistance");
  const field = document.createElement("input");
  field.type = "text";
  field.inputMode = "numeric";
  field.className = "tb-input";
  field.dataset.key = "tsumego.wall";
  field.setAttribute("aria-label", name);
  field.step = "1";

  /** The board the notes below speak of; another one drops them. */
  let board = 0;
  /** Why 加围墙 built none. */
  let failed: ProductMessage | null = null;
  /** A distance in range that the problem leaves no room for, as typed. */
  let refused: { text: string; note: ProductMessage } | null = null;
  /** The options sent last, until the view shows them: changes in a row add up. */
  let sent: TsumegoFrameSettings | null = null;
  /** The distance sent last and not yet answered: the field keeps it, whatever views come first. */
  let asked: { text: string } | null = null;

  /** 墙面间距 as typed: a distance the wall can have, else marked with the reason and kept as typed
   *  until changed (the wall and its saved distance stay). */
  function read(s: TsumegoSessionView): WallDraft {
    const checked = validateWallDistance(field.value, s.board_size);
    const note = checked.ok ? (refused?.text === field.value ? refused.note : null) : frameFailureMessage(checked.failure);
    field.classList.toggle("invalid", !!note);
    field.setAttribute("aria-invalid", String(!!note));
    distanceNotes.show(note ? [note] : []);
    if (note || !checked.ok) return { ok: false, note: note! };
    return { ok: true, value: checked.value === (sent ?? s.frame).wallDistance ? null : checked.value };
  }

  /** Sends the options with `patch` over them. A 墙面间距 typed but not yet entered goes with them, or
   *  stops them when it is no distance. Whether the core took them. */
  async function set(patch: Partial<TsumegoFrameSettings>): Promise<boolean> {
    const s = state.view?.tsumego;
    if (!s) return false;
    const typed = read(s);
    if (!typed.ok) {
      shell.repaint();
      return false;
    }
    shell.settled(field);
    const entry = asked = { text: field.value };
    const settings = sent = { ...(sent ?? s.frame), ...(typed.value === null ? {} : { wallDistance: typed.value }), ...patch };
    ui.note = failed = null;
    const r = await send({ op: "SetFrameSettings", settings });
    const taken = r !== null && r.type !== "Refused" && r.type !== "TsumegoNotFramed";
    if (sent === settings && (!taken || state.view?.tsumego?.phase !== "Analyzing")) sent = null;
    // A later entry, or another session, has nothing to do with this answer.
    if (asked !== entry) return taken;
    asked = null;
    if (r?.type === "TsumegoNotFramed" && field.value === entry.text) {
      refused = { text: entry.text, note: frameFailureMessage(r.reason) };
      read(s);
    }
    shell.repaint();
    return taken;
  }

  /** 加围墙／去掉围墙. A 墙面间距 still being typed is taken first; when it is none, or not taken, no
   *  wall is built. */
  async function toggle(): Promise<void> {
    const s = state.view?.tsumego;
    if (!s) return;
    const on = !s.applied;
    if (on) {
      const typed = read(s);
      if (!typed.ok) return shell.repaint();
      if (typed.value !== null && !(await set({}))) return;
    }
    ui.note = failed = null;
    const r = await send({ op: "SetWall", on });
    if (r?.type === "TsumegoNotFramed") failed = frameFailureMessage(r.reason);
    shell.repaint();
  }

  function apply(): void {
    const s = state.view?.tsumego;
    if (!s) return;
    const typed = read(s);
    if (typed.ok && typed.value !== null) void set({});
    else shell.repaint();
  }
  field.addEventListener("change", apply);
  field.addEventListener("keydown", (e) => {
    if (e.key !== "Enter" || e.isComposing) return;
    e.preventDefault();
    apply();
  });

  const onOff = segment("tsumego.wallSwitch", "", () => void toggle());
  const komi = text("ts-label");
  komi.dataset.name = "tsumego.komi";
  const notes = noteList("tsumego.wallNotes");
  const attacker = choices("tsumego.attacker", t("TsumeGoFrame.lblAttacker"), [
    ["Auto", t("TsumeGoFrame.rdoAutoDetect")],
    ["Black", t("TsumeGoFrame.rdoBlackAttack")],
    ["White", t("TsumeGoFrame.rdoWhiteAttack")],
  ], (value) => void set({ attacker: value }));
  // `tsumego.attacker` names the resolved side; two parts of one name would be taken for each other.
  attacker.el.dataset.name = "tsumego.attackers";
  const badge = text("ts-badge");
  badge.dataset.name = "tsumego.attacker";
  const koThreat = choices("tsumego.ko", t("TsumeGoFrame.lblKoThreat"), [
    ["Both", t("TsumeGoFrame.rdoKoBoth")],
    ["Attacker", t("TsumeGoFrame.rdoKoAttacker")],
    ["Defender", t("TsumeGoFrame.rdoKoDefender")],
    ["None", t("TsumeGoFrame.rdoKoNone")],
  ], (value) => void set({ koThreat: value }));
  const koNotes = noteList("tsumego.koNotes");
  const distance = caption(name);
  distance.append(stepper(field));
  const distanceNotes = noteList("tsumego.distanceNotes");
  const boxOnly = segment("tsumego.boxOnly", product("tsumegoBoxOnly"), () => {
    const s = state.view?.tsumego;
    if (s) void set({ allowBoxOnly: !(sent ?? s.frame).allowBoxOnly });
  }, product("tsumegoBoxOnlyTip"));
  const el = section(product("tsumegoWall"),
    box("ts-group", capsule("tsumego.walling", "", onOff), komi),
    notes.el,
    box("ts-group", attacker.el, badge),
    koThreat.el, koNotes.el,
    capsule("tsumego.wallDistance", name, distance), distanceNotes.el,
    capsule("tsumego.toggles", "", boxOnly));

  function clear(): void {
    failed = refused = sent = asked = null;
    field.classList.remove("invalid");
    field.removeAttribute("aria-invalid");
    distanceNotes.show([]);
  }

  return {
    el,
    show(s) {
      if (sent && SETTINGS.every((k) => sent![k] === s.frame[k])) sent = null;
      const shown = state.view?.document.id ?? 0;
      if (board !== shown) {
        const waiting = { sent, asked };
        clear();
        ({ sent, asked } = waiting);
        board = shown;
      }
      setText(onOff, product(s.applied ? "tsumegoWallRemove" : "tsumegoWallAdd"));
      setText(komi, s.applied ? product("tsumegoFrameKomi", String(s.applied.komi)) : "");
      komi.hidden = !s.applied;
      notes.show([...(failed ? [failed] : []), ...hiddenMoves(s)]);
      attacker.set(s.frame.attacker);
      const resolved = autoAttacker(s);
      setText(badge, resolved ? product(resolved === "Black" ? "tsumegoAutoBlack" : "tsumegoAutoWhite") : "");
      badge.hidden = !resolved;
      koThreat.set(s.frame.koThreat);
      koNotes.show(noRoom(s));
      field.min = String(s.wall_distance_min);
      field.max = String(s.wall_distance_max);
      if (!asked && document.activeElement !== field && !shell.typing(field) && !field.classList.contains("invalid")) field.value = String(s.frame.wallDistance);
      setOn(boxOnly, s.frame.allowBoxOnly);
    },
    clear,
  };
}
