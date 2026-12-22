// 手顺: the problem, then every move of the selected line with what else was played in its place
// (另试). The core keeps the line (`TsumegoSessionView.trail`); a row only goes to its move.
import { run } from "../app";
import type { Stone, TsumegoTrailMove } from "../contract/generated";
import { product } from "../i18n";
import { box, button, capsule, change, type Part, pointNames, segment, send, setText, text } from "./parts";
import { focusedControl, restoreFocus } from "./interact";

const PROBLEM = 0;
const goTo = (node: number) => void run({ type: "GotoNode", node });

function mark(row: HTMLElement, name: HTMLElement, shown: boolean): void {
  row.classList.toggle("current", shown);
  if (shown) name.setAttribute("aria-current", "step");
  else name.removeAttribute("aria-current");
}

export function trailBlock(): Part {
  const el = box("ts-trail");
  el.dataset.name = "tsumego.trail";
  el.setAttribute("role", "group");
  el.setAttribute("aria-label", product("tsumegoTrail"));

  let first: Stone = "Black";
  const problem = button(`tsumego.step.${PROBLEM}`, "ts-goto", () => goTo(PROBLEM));
  const side = segment("tsumego.side", "", () => void change({ op: "SetProblemToPlay", color: first === "Black" ? "White" : "Black" }), product("tsumegoSwitchSideTip"));
  const edit = segment("tsumego.edit", product("tsumegoEdit"), () => void send({ op: "EditProblem" }));
  const problemRow = box("ts-step ts-step-problem", problem, capsule("tsumego.problem", "", side, edit));
  problemRow.dataset.name = "tsumego.row.0";
  el.append(problemRow);

  let shown = "";
  return {
    el,
    show(s) {
      const { trail } = s;
      if (!trail) return;
      const { key, name } = pointNames(s.board_size);
      const next = JSON.stringify([trail, s.problem_to_play, key]);
      if (next === shown) return;
      shown = next;
      first = s.problem_to_play;
      setText(problem, product(first === "Black" ? "tsumegoProblemBlack" : "tsumegoProblemWhite"));
      setText(side, product(first === "Black" ? "tsumegoSwitchToWhite" : "tsumegoSwitchToBlack"));
      mark(problemRow, problem, trail.shown === 0);
      const move = ({ point }: TsumegoTrailMove) => (point ? name(point) : product("tsumegoProofPass"));
      const held = focusedControl(el);
      el.replaceChildren(problemRow, ...trail.steps.map(({ played, others }, i) => {
        const go = button(`tsumego.step.${played.node}`, "ts-goto", () => goTo(played.node));
        go.append(text(`ts-stone ${played.color === "Black" ? "black" : "white"}`, String(i + 1)), text("ts-coord", move(played)));
        const row = box("ts-step", go);
        row.dataset.name = `tsumego.row.${played.node}`;
        mark(row, go, i + 1 === trail.shown);
        if (others.length) {
          const tried = box("ts-others", text("ts-label", product("tsumegoOthers")),
            ...others.map((o) => capsule(`tsumego.others.${o.node}`, "", segment(`tsumego.other.${o.node}`, move(o), () => goTo(o.node)))));
          tried.setAttribute("role", "group");
          tried.setAttribute("aria-label", product("tsumegoOthers"));
          row.append(tried);
        }
        return row;
      }));
      el.classList.toggle("long", trail.steps.length > 2);
      restoreFocus(el, held);
    },
  };
}
