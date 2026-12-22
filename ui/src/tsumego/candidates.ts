// Whose turn it is and the moves the engine offers there. The core decides which moves those are
// and in what order; while the pointer or the keyboard is in the list its rows keep their places
// and lines.
import { state } from "../app";
import type { CandidateView, Point } from "../contract/generated";
import { product } from "../i18n";
import { type Attention, focusedControl, NO_ATTENTION, restoreFocus } from "./interact";
import { analysisReason, type CandidateRow, candidateRows, CONTINUATION, samePoint } from "./model";
import { box, button, greyed, noteList, type Part, pointNames, send, setText, shell, text } from "./parts";

let attention = NO_ATTENTION;
type Offer = CandidateView & { point: Point };
let previewed: Offer | null = null;

/** The suggested move under the pointer or the keyboard in the panel, with the continuation its
 *  row writes out: the main board numbers it. */
export function panelPreview(): CandidateView | null {
  return previewed;
}

/** What the pointer or the keyboard is on in the panel, wherever the panel stands. */
export function attend(next: Attention): void {
  if (next.list === attention.list && next.key === attention.key) return;
  attention = next;
  if (!next.key && previewed) {
    previewed = null;
    shell.boardChanged();
  }
  shell.repaint();
}

const keyOf = (p: Point) => `tsumego.play.${p.x}.${p.y}`;

interface Row {
  el: HTMLButtonElement;
  letter: HTMLElement;
  coord: HTMLElement;
  share: HTMLElement;
  tried: HTMLElement;
  line: HTMLElement;
}

/** The suggested moves, and `turn`, the line which says whose turn it is and stands over them. */
export function candidateBlock(): Part & { turn: HTMLElement } {
  const turn = box("ts-heading");
  turn.setAttribute("role", "heading");
  turn.setAttribute("aria-level", "2");
  turn.dataset.name = "tsumego.turn";
  const list = box("ts-moves");
  list.dataset.name = "tsumego.candidates";
  list.setAttribute("role", "group");
  list.setAttribute("aria-label", product("tsumegoCandidates"));
  const reason = noteList("tsumego.reason");
  const el = box("ts-candidates", list, reason.el);

  /** The rows of the position `version` names, kept through changes of rank. */
  const rows = new Map<string, Row>();
  let version = "";
  let shown: CandidateRow<Offer>[] = [];

  function row(point: Point): Row {
    const key = keyOf(point);
    const known = rows.get(key);
    if (known) return known;
    const at = version;
    const b = button(key, "ts-move", () => {
      const target = state.view?.tsumego?.target;
      if (b.getAttribute("aria-disabled") !== "true" && target?.version === at) void send({ op: "PlayCandidate", version: at, point });
    });
    const [letter, coord, share, tried, line] = ["ts-letter", "ts-coord", "ts-share", "ts-badge", "ts-line"].map((c) => text(c));
    tried.textContent = product("tsumegoTried");
    const rest = text("ts-rest");
    rest.append(tried, line);
    b.append(letter, coord, share, rest);
    const made = { el: b, letter, coord, share, tried, line };
    rows.set(key, made);
    return made;
  }

  return {
    el,
    turn,
    show(s) {
      const { target, trail } = s;
      setText(turn, product(state.view?.position.to_play === "White" ? "tsumegoTurnWhite" : "tsumegoTurnBlack"));
      if (version !== (target?.version ?? "")) {
        version = target?.version ?? "";
        rows.clear();
        shown = [];
      }
      const analysis = target ? state.view?.analysis ?? null : null;
      const offers = (analysis?.candidates ?? []).filter((c): c is Offer => !!c.point);
      shown = candidateRows(shown, offers, attention.list);
      // Every move already played here is on the line ahead or beside it.
      const ahead = trail?.steps[trail.shown];
      const played = ahead ? [ahead.played, ...ahead.others] : [];
      const { name } = pointNames(s.board_size);
      const before = previewed;
      previewed = shown.find(({ line, offer }) => offer && !target?.picking && attention.key === keyOf(line.point))?.line ?? null;
      const next = shown.map(({ line, offer }, i) => {
        const { point } = line;
        const r = row(point);
        const off = !offer || !!target?.picking;
        setText(r.letter, String.fromCharCode(65 + i));
        r.letter.classList.toggle("first", i === 0);
        setText(r.coord, name(point));
        setText(r.share, offer && analysis ? `${(analysis.visits ? (offer.visits / analysis.visits) * 100 : 0).toFixed(1)}%` : "–");
        r.tried.hidden = !played.some((m) => m.point && samePoint(m.point, point) && m.color === state.view?.position.to_play);
        setText(r.line, line.pv.slice(1, CONTINUATION).map((p) => (p ? name(p) : product("tsumegoProofPass"))).join(" → "));
        greyed(r.el, off);
        return r.el;
      });
      if (list.children.length !== next.length || next.some((e, i) => list.children[i] !== e)) {
        const held = focusedControl(list);
        list.replaceChildren(...next);
        restoreFocus(el.closest<HTMLElement>(".ts-panel") ?? el, held);
      }
      list.hidden = !next.length;
      // Held rows may stay with none of them left to play: the reason stands beside them.
      const why = shown.some(({ offer }) => offer) ? null : analysisReason(s);
      reason.show(why ? [why] : []);
      // The room of the rows is kept while the next ones are on their way.
      el.classList.toggle("waiting", s.analysis === "Running");
      if (before !== previewed) shell.boardChanged();
    },
  };
}
