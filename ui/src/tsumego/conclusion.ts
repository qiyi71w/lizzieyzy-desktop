// What the verification says of the shown position, on the first page under whose turn it is and on
// the second above its controls: the result with the proved move to play, or why there is none yet.
import type { TsumegoTargetView } from "../contract/generated";
import { icon } from "../design/icons";
import { product } from "../i18n";
import { proofResult } from "./model";
import { box, capsule, type Part, pointNames, segment, send, setText, text } from "./parts";
import { verifyPart } from "./verify";

let made: Part | undefined;
/** One conclusion, on whichever page is shown. */
export const conclusionPart = (): Part => (made ??= make());

function make(): Part {
  let shown: TsumegoTargetView | null = null;
  const result = text("ts-conclusion-text");
  result.setAttribute("role", "status");
  const detail = (name: string) => {
    const e = text("ts-conclusion-detail");
    e.dataset.name = `tsumego.conclusion.${name}`;
    return e;
  };
  const threats = detail("threats");
  const threatFirst = detail("threatFirst");
  const snapback = detail("snapback");
  const play = segment("tsumego.conclusion.play", "", () => {
    if (shown?.proof && !verifyPart().settle()) void send({ op: "TryProof", version: shown.version, task: shown.proof.task });
  });
  play.classList.add("ts-primary");
  const playing = capsule("tsumego.conclusion.controls", "", play);
  let mark = icon("check");
  const el = box("ts-conclusion", mark, result, threats, threatFirst, snapback, playing);
  el.dataset.name = "tsumego.conclusion";
  return {
    el,
    show({ target, board_size }) {
      const outcome = target && proofResult(target);
      const proof = target?.proof;
      el.hidden = !outcome;
      shown = outcome ? target : null;
      if (!target || !proof || !outcome) return;
      const { proved } = outcome;
      el.classList.toggle("open", !proved);
      const sign = proved ? "check" : "help";
      if (mark.dataset.icon !== sign) {
        const next = icon(sign);
        mark.replaceWith(next);
        mark = next;
      }
      setText(result, product(outcome.key, product(target.to_play === "Black" ? "tsumegoTargetBlackTurn" : "tsumegoTargetWhiteTurn"),
        product(target.color === "Black" ? "tsumegoTargetBlack" : "tsumegoTargetWhite")));
      const { black_threats: black, white_threats: white } = target;
      setText(threats, black || white ? product("tsumegoProofThreatCounts", black, white) : "");
      setText(threatFirst, proof.threat_first ? product("tsumegoProofThreatFirst") : "");
      setText(snapback, proof.snapback ? product("tsumegoProofSnapback") : "");
      // The core takes the proved move only while no reply of the proof is open (回看证明).
      const first = proof.threat_first || proof.branch ? null : proof.first;
      playing.hidden = !first;
      if (first) setText(play, product("tsumegoProofTry", pointNames(board_size).name(first)));
    },
  };
}
