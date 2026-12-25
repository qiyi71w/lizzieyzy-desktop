// 试下's first page under the engine's line: 手顺, whose turn it is with the verification's conclusion
// and the suggested moves, and the way to the second page. While the engine cannot analyse the shown
// board the verification stands first.
import { icon } from "../design/icons";
import { product } from "../i18n";
import { candidateBlock } from "./candidates";
import { conclusionPart } from "./conclusion";
import { hiddenMoves, verifiesFirst } from "./model";
import { box, capsule, noteList, type Part, segment, shell, ui } from "./parts";
import { trailBlock } from "./trail";
import { verifyPart } from "./verify";

export function solvePage(): Part {
  const verification = verifyPart();
  const conclusion = conclusionPart();
  const verify = box("ts-verify-mount");
  verify.dataset.name = "tsumego.mount.verify";
  verify.hidden = true;
  const trail = trailBlock();
  const hidden = noteList("tsumego.hidden");
  const moves = candidateBlock();
  const more = segment("tsumego.more", product("tsumegoMore"), () => {
    ui.second = true;
    shell.repaint();
    shell.focus("tsumego.toTrail");
  });
  more.append(icon("chevron-right"));
  const el = box("ts-page", box("ts-scroll",
    verify,
    trail.el,
    hidden.el,
    box("ts-next", moves.turn, conclusion.el, moves.el),
    box("ts-more", capsule("tsumego.moreCap", "", more))));
  return {
    el,
    show(s) {
      const stands = verifiesFirst(s, !verify.hidden && verification.el.parentElement === verify);
      verify.hidden = !stands;
      if (stands) {
        if (verification.el.parentElement !== verify) verify.append(verification.el);
        verification.show(s);
      } else verification.leave(s);
      if (conclusion.el.parentElement !== moves.turn.parentElement) moves.turn.after(conclusion.el);
      trail.show(s);
      hidden.show(hiddenMoves(s));
      conclusion.show(s);
      moves.show(s);
    },
  };
}
