// 死活围墙 around the problem: 加围墙／去掉围墙 and the options it is built with.
import { state } from "../app";
import type { TsumegoFrameSettings } from "../contract/generated";
import { stepper } from "../design/stepper";
import { product, t } from "../i18n";
import { autoAttacker, wallNotes } from "./model";
import { box, capsule, caption, change, choices, noteList, type Part, section, segment, setOn, setText, shell, text, ui } from "./parts";
import { frameFailureMessage, type ProductMessage, validateWallDistance } from "./validation";

/** 墙面间距 as the field shows it: `null` when it shows the distance in use, a new distance, or why
 *  the typed text is no distance. */
type WallDraft = { ok: true; value: number | null } | { ok: false; note: ProductMessage };

export interface WallSection extends Part {
  /** Forgets a distance typed and refused: another session starts. */
  clear(): void;
}

export function wallSection(): WallSection {
  const name = t("TsumeGoFrame.lblWallDistance");
  const field = document.createElement("input");
  field.type = "text";
  field.inputMode = "numeric";
  field.className = "tb-input";
  field.dataset.key = "tsumego.wall";
  field.setAttribute("aria-label", name);
  field.step = "1";

  /** 墙面间距 as typed: a whole number in range, else marked with the reason and kept as typed
   *  until changed (the saved distance stays). */
  function read(): WallDraft {
    const s = state.view?.tsumego;
    if (!s) return { ok: true, value: null };
    const checked = validateWallDistance(field.value, s.board_size);
    field.classList.toggle("invalid", !checked.ok);
    field.setAttribute("aria-invalid", String(!checked.ok));
    if (!checked.ok) return { ok: false, note: frameFailureMessage(checked.failure) };
    return { ok: true, value: checked.value === s.frame.wallDistance ? null : checked.value };
  }
  function refuse(note: ProductMessage | null): void {
    ui.note = note;
    shell.repaint();
  }

  /** The settings the core answered for, with `patch` over them. A 墙面间距 typed but not yet entered
   *  goes with them, or stops them when it is out of range. Whether the core took them: false when
   *  they were refused or could not be saved. */
  async function set(patch: Partial<TsumegoFrameSettings>): Promise<boolean> {
    const s = state.view?.tsumego;
    if (!s) return false;
    const typed = read();
    if (!typed.ok) {
      refuse(typed.note);
      return false;
    }
    const distance = typed.value === null ? {} : { wallDistance: typed.value };
    const r = await change({ op: "SetFrameSettings", settings: { ...s.frame, ...distance, ...patch } }, "tsumegoVariationsReset");
    return r !== null && r.type !== "Refused";
  }

  /** 加围墙／去掉围墙. A 墙面间距 still being typed is taken first; out of range, or not taken, no
   *  wall is built. */
  async function toggle(): Promise<void> {
    const on = !state.view?.tsumego?.applied;
    if (on) {
      const typed = read();
      if (!typed.ok) return refuse(typed.note);
      if (typed.value !== null && !(await set({ wallDistance: typed.value }))) return;
    }
    await change({ op: "SetWall", on });
  }

  function apply(): void {
    const typed = read();
    if (typed.ok && typed.value !== null) void set({ wallDistance: typed.value });
    else refuse(typed.ok ? null : typed.note);
  }
  field.addEventListener("change", apply);
  field.addEventListener("keydown", (e) => {
    if (e.key !== "Enter" || e.isComposing) return;
    e.preventDefault();
    apply();
  });

  const onOff = segment("tsumego.wallSwitch", "", () => void toggle());
  const badge = text("ts-badge");
  badge.dataset.name = "tsumego.attacker";
  const komi = text("ts-label");
  komi.dataset.name = "tsumego.komi";
  const attacker = choices("tsumego.attacker", t("TsumeGoFrame.lblAttacker"), [
    ["Auto", t("TsumeGoFrame.rdoAutoDetect")],
    ["Black", t("TsumeGoFrame.rdoBlackAttack")],
    ["White", t("TsumeGoFrame.rdoWhiteAttack")],
  ], (value) => void set({ attacker: value }));
  const koThreat = choices("tsumego.ko", t("TsumeGoFrame.lblKoThreat"), [
    ["Both", t("TsumeGoFrame.rdoKoBoth")],
    ["Attacker", t("TsumeGoFrame.rdoKoAttacker")],
    ["Defender", t("TsumeGoFrame.rdoKoDefender")],
    ["None", t("TsumeGoFrame.rdoKoNone")],
  ], (value) => void set({ koThreat: value }));
  const distance = caption(name);
  distance.append(stepper(field));
  const boxOnly = segment("tsumego.boxOnly", product("tsumegoBoxOnly"), () => void set({ allowBoxOnly: !state.view?.tsumego?.frame.allowBoxOnly }), product("tsumegoBoxOnlyTip"));
  const preview = segment("tsumego.preview", product("tsumegoPreview"), () => {
    ui.preview = !ui.preview;
    shell.repaint();
    shell.boardChanged();
  }, product("tsumegoPreviewTip"));
  const notes = noteList("tsumego.wallNotes");
  const el = section(product("tsumegoWall"),
    box("ts-group", capsule("tsumego.walling", "", onOff), badge, komi),
    box("ts-group", attacker.el, koThreat.el, capsule("tsumego.wallDistance", name, distance), capsule("tsumego.toggles", "", boxOnly, preview)),
    notes.el);

  return {
    el,
    show(s) {
      setText(onOff, product(s.applied ? "tsumegoWallRemove" : "tsumegoWallAdd"));
      const resolved = autoAttacker(s);
      setText(badge, resolved ? product(resolved === "Black" ? "tsumegoAutoBlack" : "tsumegoAutoWhite") : "");
      badge.hidden = !resolved;
      setText(komi, s.applied ? product("tsumegoFrameKomi", String(s.applied.komi)) : "");
      komi.hidden = !s.applied;
      attacker.set(s.frame.attacker);
      koThreat.set(s.frame.koThreat);
      field.min = String(s.wall_distance_min);
      field.max = String(s.wall_distance_max);
      if (document.activeElement !== field && !shell.typing(field) && !field.classList.contains("invalid")) field.value = String(s.frame.wallDistance);
      setOn(boxOnly, s.frame.allowBoxOnly);
      setOn(preview, ui.preview);
      preview.hidden = !!s.applied;
      notes.show(wallNotes(s, ui.preview).filter((n) => n.key !== ui.note?.key));
    },
    clear() {
      field.classList.remove("invalid");
      field.removeAttribute("aria-invalid");
    },
  };
}
