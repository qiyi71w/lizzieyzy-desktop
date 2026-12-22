// 试下's first page under the engine's line: 手顺, whose turn it is and the suggested moves, and the
// way to the second page.
import { icon } from "../design/icons";
import { product } from "../i18n";
import { candidateBlock } from "./candidates";
import { conclusionBlock } from "./conclusion";
import { box, capsule, type Part, segment, shell, ui } from "./parts";
import { trailBlock } from "./trail";

export function solvePage(): Part {
  /** Where the verification stands while the engine cannot analyse the shown board. */
  const verify = box("ts-verify-mount");
  verify.dataset.name = "tsumego.mount.verify";
  verify.hidden = true;
  const trail = trailBlock();
  const conclusion = conclusionBlock();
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
    box("ts-next", conclusion.el, moves.el),
    box("ts-more", capsule("tsumego.moreCap", "", more))));
  return {
    el,
    show(s) {
      trail.show(s);
      conclusion.show(s);
      moves.show(s);
    },
  };
}
