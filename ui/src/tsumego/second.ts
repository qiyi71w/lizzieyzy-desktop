// 试下's second page: back to 手顺, then the verification and 死活围墙, each a section of its own.
import { state } from "../app";
import { icon } from "../design/icons";
import { product } from "../i18n";
import { box, capsule, segment, send, shell, ui } from "./parts";
import { verifySection } from "./verify";
import { wallSection, type WallSection } from "./wall";

export function secondPage(): WallSection {
  const back = segment("tsumego.toTrail", "", () => {
    // 回看证明 ends with its page: the first one offers the proved move again.
    const target = state.view?.tsumego?.target;
    if (target?.proof?.branch) void send({ op: "BrowseProof", version: target.version, task: target.proof.task, path: null });
    ui.second = false;
    shell.repaint();
    shell.focus("tsumego.more");
  });
  back.append(icon("back"), product("tsumegoToTrail"));
  const edit = segment("tsumego.editHere", product("tsumegoEdit"), () => void send({ op: "EditProblem" }));
  const verify = verifySection();
  const wall = wallSection();
  const el = box("ts-page", box("ts-head", capsule("tsumego.toTrailCap", "", back), capsule("tsumego.editCap", "", edit)), box("ts-scroll", verify.el, wall.el));
  return {
    el,
    show(s) {
      verify.show(s);
      wall.show(s);
    },
    clear: wall.clear,
  };
}
