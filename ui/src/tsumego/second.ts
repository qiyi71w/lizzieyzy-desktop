// 试下's second page: back to 手顺, then the verification and 死活围墙, each a section of its own.
import { state } from "../app";
import { icon } from "../design/icons";
import { product } from "../i18n";
import { conclusionPart } from "./conclusion";
import { box, capsule, segment, send, shell, ui } from "./parts";
import { endPicking, verifyPart } from "./verify";
import { wallSection, type WallSection } from "./wall";

export function secondPage(): WallSection {
  const back = segment("tsumego.toTrail", "", () => {
    // 选棋块 and 回看证明 end with their page: the first one offers the proved move again.
    endPicking();
    const target = state.view?.tsumego?.target;
    if (target?.proof?.branch) void send({ op: "BrowseProof", version: target.version, task: target.proof.task, path: null });
    ui.second = false;
    shell.repaint();
    shell.focus("tsumego.more");
  });
  back.append(icon("back"), product("tsumegoToTrail"));
  const edit = segment("tsumego.editHere", product("tsumegoEdit"), () => void send({ op: "EditProblem" }));
  const verify = verifyPart();
  const conclusion = conclusionPart();
  const wall = wallSection();
  const scroll = box("ts-scroll", verify.el, wall.el);
  const el = box("ts-page", box("ts-head", capsule("tsumego.toTrailCap", "", back), capsule("tsumego.editCap", "", edit)), scroll);
  return {
    el,
    show(s) {
      if (verify.el.parentElement !== scroll) scroll.prepend(verify.el);
      if (conclusion.el.parentElement !== verify.result) verify.result.append(conclusion.el);
      verify.show(s);
      conclusion.show(s);
      wall.show(s);
    },
    clear: wall.clear,
  };
}
