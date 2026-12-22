// A proved result on the first page, above the engine's moves, with the proved move to play.
import type { TsumegoTargetView } from "../contract/generated";
import { icon } from "../design/icons";
import { product } from "../i18n";
import { box, capsule, type Part, pointNames, segment, send, setText, text } from "./parts";
import { PROOF_STATUS } from "./verify";

export function conclusionBlock(): Part {
  let shown: TsumegoTargetView | null = null;
  const result = text("ts-conclusion-text");
  result.setAttribute("role", "status");
  const play = segment("tsumego.conclusion.play", "", () => {
    if (shown?.proof) void send({ op: "TryProof", version: shown.version, task: shown.proof.task });
  });
  const playing = capsule("tsumego.conclusion.controls", "", play);
  const el = box("ts-conclusion", icon("check"), result, playing);
  el.dataset.name = "tsumego.conclusion";
  return {
    el,
    show({ target, board_size }) {
      const proof = target?.status === "Ready" && !target.picking ? target.proof : null;
      const proved = proof?.status === "Alive" || proof?.status === "Dead" || proof?.status === "Seki";
      el.hidden = !proved;
      shown = proved ? target : null;
      if (!target || !proved) return;
      const { name } = pointNames(board_size);
      const group = product("tsumegoTargetSummary", product(target.color === "Black" ? "tsumegoTargetBlack" : "tsumegoTargetWhite"), target.anchors.map(name).join(", "));
      setText(result, `${group} · ${product(PROOF_STATUS[proof.status])}`);
      // The core takes the proved move only while no reply of the proof is open (回看证明).
      const first = proof.threat_first || proof.branch ? null : proof.first;
      playing.hidden = !first;
      if (first) setText(play, product("tsumegoProofTry", name(first)));
    },
  };
}
