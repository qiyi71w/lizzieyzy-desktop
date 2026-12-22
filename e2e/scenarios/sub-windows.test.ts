// Two windows of their own: 分析 > 超级鹰眼 opens the hawkeye window, whose 简易列表 lists the
// analysed move once the engine's analysis arrives; Y pressed in that window closes it. 窗口 >
// 面板 > GTP 控制台 opens the GTP console; a command typed into it and sent with Return is answered in the
// console, and the engine's log has the command. Structure only: no analysis value is asserted.

import { clickBoard, pageShowsCurrent } from "../harness/board.ts";
import { clickInWindow } from "../harness/controls.ts";
import { engineReady, gtpCommands } from "../harness/engine.ts";
import { scenario } from "../harness/scenario.ts";
import { ENGINE_ID } from "../harness/session.ts";

/** The windows' labels (src-tauri). */
const HAWKEYE = "hawkeye";
const CONSOLE = "gtp-console";
/** A command the application itself does not send. */
const COMMAND = "get_komi";

scenario("hawkeye and GTP console windows show the engine's data", { engine: true }, async (s) => {
  await engineReady(s, ENGINE_ID);
  // One move, so that the hawkeye has a move to list once its position is analysed.
  await clickBoard(s, { x: 3, y: 3 });
  await s.waitFor("the move played, the page on it", (o) => o.view.position.move_number === 1 && pageShowsCurrent(o));

  await s.input.click("Menu.analyze");
  await s.input.click("Menu.hawkEye");
  const tab = await s.until("the hawkeye window open with its page tabs", async () => {
    const open = (await s.windows()).some((w) => w.label === HAWKEYE && w.visible);
    return open && (await s.ui()).hawkeye.primary?.report?.targets.find((t) => t.key === "hawkeye.page.1");
  });
  await clickInWindow(s, HAWKEYE, tab);
  await s.waitFor("the hawkeye's 简易列表 listing the analysed move", (o) => {
    const report = o.ui.hawkeye.primary?.report;
    return !!o.view.hawkeye?.primary.moves.some((m) => m.analyzed) && report?.topPage === 1 && report.rows.length > 0;
  }, 30_000);
  // The tab took the keyboard: Y in the hawkeye window closes it.
  await s.input.key("y");
  await s.until("the hawkeye window closed", async () => {
    const o = await s.observe();
    return o.view.hawkeye === null && o.ui.hawkeye.primary === null && !(await s.windows()).some((w) => w.label === HAWKEYE);
  });

  await s.input.click("Menu.window");
  await s.input.click("Menu.panel");
  await s.input.click("Menu.gtpPanel");
  const field = await s.until("the GTP console open with its command field", async () => {
    const open = (await s.windows()).some((w) => w.label === CONSOLE && w.visible);
    const control = (await s.ui()).gtpConsole.window?.controls.find((c) => c.key === "gtp.command");
    return open && control && { x: control.x + control.width / 2, y: control.y + control.height / 2 };
  });
  const sentBefore = gtpCommands(s).filter((c) => c === COMMAND).length;
  await clickInWindow(s, CONSOLE, field);
  await s.input.text(COMMAND);
  await s.input.key("Return");
  await s.until(`the console showing ${COMMAND} and the engine's answer`, async () => {
    const tail = (await s.ui()).gtpConsole.window?.tail ?? "";
    const sent = tail.lastIndexOf(`> ${COMMAND}`);
    return sent >= 0 && /\n =/.test(tail.slice(sent));
  });
  await s.until(`the engine's log having ${COMMAND}`, async () => gtpCommands(s).filter((c) => c === COMMAND).length > sentBefore);
});
