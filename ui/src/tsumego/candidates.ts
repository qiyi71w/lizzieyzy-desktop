// Whose turn it is and the moves the engine offers there. The core decides which moves those are
// and in what order; while the pointer or the keyboard is in the list its rows keep their places
// and lines. The list always has the room of three rows, each as high as the fullest one can be: an
// engine's report moves nothing below it.
import { state } from "../app";
import type { BoardSize, CandidateView, Point, TsumegoAnalysis } from "../contract/generated";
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

/** The states in which moves are listed or the next report may bring some. */
const LISTS: Partial<Record<TsumegoAnalysis, true>> = { Running: true, Stopped: true, Limit: true, Starting: true };

/** Between the moves of a continuation. */
const THEN = " → ";

let widest = { key: "", name: "" };
/** The widest name a point has on this board. */
function widestName(size: BoardSize): string {
  const { key, name } = pointNames(size);
  if (widest.key === key) return widest.name;
  const type = getComputedStyle(document.documentElement);
  const pen = document.createElement("canvas").getContext("2d")!;
  pen.font = `${type.getPropertyValue("--ds-size-s")} ${type.getPropertyValue("--ds-font")}`;
  const width = (label: string) => pen.measureText(label).width;
  const longest = (labels: string[]) => labels.reduce((a, b) => (width(b) > width(a) ? b : a));
  const columns = Array.from({ length: size.width }, (_, x) => name({ x, y: 0 }));
  const x = columns.indexOf(longest(columns));
  const column = Array.from({ length: size.height }, (_, y) => name({ x, y }));
  widest = { key, name: longest(column) };
  return widest.name;
}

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
  // Never seen: the fullest row there can be on this board, which gives every place its height.
  const fullest = { coord: text("ts-coord"), line: text("ts-line") };
  const room = box("ts-move ts-room", fullest.coord, text("ts-badge", product("tsumegoTried")), fullest.line);
  room.setAttribute("aria-hidden", "true");
  list.append(room);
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
    b.append(letter, coord, share, tried, line);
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
      const most = widestName(s.board_size);
      setText(fullest.coord, most);
      setText(fullest.line, Array<string>(CONTINUATION - 1).fill(most).join(THEN));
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
        setText(r.line, line.pv.slice(1, CONTINUATION).map((p) => (p ? name(p) : product("tsumegoProofPass"))).join(THEN));
        greyed(r.el, off);
        return r.el;
      });
      if (list.children.length !== next.length + 1 || next.some((e, i) => list.children[i + 1] !== e)) {
        const held = focusedControl(list);
        list.replaceChildren(room, ...next);
        restoreFocus(el.closest<HTMLElement>(".ts-panel") ?? el, held);
      }
      list.hidden = !next.length && !(s.analysis && LISTS[s.analysis]);
      // Held rows may stay with none of them left to play: the reason stands over what is below them.
      const why = shown.some(({ offer }) => offer) ? null : analysisReason(s);
      reason.show(why ? [why] : []);
      if (before !== previewed) shell.boardChanged();
    },
  };
}
