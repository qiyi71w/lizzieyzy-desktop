// Two windows of their own: 分析 > 超级鹰眼 opens the hawkeye window, whose 简易列表 lists the
// analysed move once the engine's analysis arrives; Y pressed in that window closes it. Closed
// maximized it opens maximized again, and its bar's button restores the size it had before. 窗口 >
// 面板 > GTP 控制台 opens the GTP console; a command typed into it and sent with Return is answered in the
// console, and the engine's log has the command. Structure only: no analysis value is asserted.

import { clickBoard, pageShowsCurrent } from "../harness/board.ts";
import { clickInWindow } from "../harness/controls.ts";
import { engineReady, gtpCommands } from "../harness/engine.ts";
import { scenario } from "../harness/scenario.ts";
import { ENGINE_ID } from "../harness/session.ts";
import { matchesFrame } from "../harness/windowFrame.ts";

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

  const hawkeyeWindow = async () => (await s.windows()).find((w) => w.label === HAWKEYE && w.visible);
  /** The hawkeye window's control `key`, once the window shows maximized or not as `maximized`. */
  const hawkeyeControl = (key: string, maximized: boolean) =>
    s.until(`the hawkeye window ${maximized ? "maximized" : "at its normal size"} with ${key}`, async () => {
      const window = await hawkeyeWindow();
      const report = (await s.ui()).hawkeye.primary?.report;
      if (!window || !report || !matchesFrame(window, report.frame, "linux")) return false;
      const targets = report.targets;
      const target = targets?.find((t) => t.key === key);
      // The close button is at the bar's right end: elsewhere, the report is of the size before,
      // as the first one is, made while the window was hidden.
      const close = targets?.find((t) => t.key === "window.close");
      const settled = !!window?.size && !!close && Math.abs(window.size[0] - close.x) < 150;
      const bar = ["minimize", "maximize", "close"].every((name) =>
        targets?.filter((t) => t.key === `window.${name}` && t.y > 0 && t.y < 32).length === 1);
      return window.maximized === maximized && settled && bar && target;
    });
  const openHawkeye = async () => {
    await s.input.click("Menu.analyze");
    await s.input.click("Menu.hawkEye");
  };
  // A window button or a tab took the keyboard: Y in the hawkeye window closes it.
  const closeHawkeye = async () => {
    await s.input.key("y");
    await s.until("the hawkeye window closed", async () => {
      const o = await s.observe();
      return o.view.hawkeye === null && o.ui.hawkeye.primary === null && !(await s.windows()).some((w) => w.label === HAWKEYE);
    });
  };

  await openHawkeye();
  await clickInWindow(s, HAWKEYE, await hawkeyeControl("hawkeye.page.1", false));
  await s.waitFor("the hawkeye's 简易列表 listing the analysed move", (o) => {
    const report = o.ui.hawkeye.primary?.report;
    return !!o.view.hawkeye?.primary.moves.some((m) => m.analyzed) && report?.topPage === 1 && report.rows.length > 0;
  }, 30_000);
  const normal = (await hawkeyeWindow())!;
  await clickInWindow(s, HAWKEYE, await hawkeyeControl("window.maximize", false));
  await hawkeyeControl("window.maximize", true);
  await closeHawkeye();

  await openHawkeye();
  await clickInWindow(s, HAWKEYE, await hawkeyeControl("window.maximize", true));
  await s.until("the hawkeye window back at the bounds it had before", async () => {
    const now = await hawkeyeWindow();
    return now?.maximized === false && String([now.position, now.size]) === String([normal.position, normal.size]);
  });
  await closeHawkeye();

  const openConsole = async () => {
    await s.input.click("Menu.window");
    await s.input.click("Menu.panel");
    await s.input.click("Menu.gtpPanel");
  };
  const consoleControl = (key: string, maximized: boolean) => s.until(`GTP console ${key}, maximized=${maximized}`, async () => {
    const window = (await s.windows()).find((w) => w.label === CONSOLE && w.visible);
    const { shown, window: report } = (await s.ui()).gtpConsole;
    if (!shown || !report || window?.maximized !== maximized || !matchesFrame(window, report.frame, "linux")) return false;
    if (report.width !== window.size?.[0] || report.height !== window.size[1]) return false;
    const controls = report.controls;
    if (!["minimize", "maximize", "close"].every((name) => controls.filter((c) =>
      c.key === `window.${name}` && c.width > 0 && c.height > 0 && c.y >= 0 && c.y + c.height <= 32).length === 1)) return false;
    const control = controls.find((c) => c.key === key);
    return control && { x: control.x + control.width / 2, y: control.y + control.height / 2 };
  });
  await openConsole();
  await clickInWindow(s, CONSOLE, await consoleControl("window.maximize", false));
  await clickInWindow(s, CONSOLE, await consoleControl("window.maximize", true));
  const field = await consoleControl("gtp.command", false);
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
  await clickInWindow(s, CONSOLE, await consoleControl("window.close", false));
  await s.until("the console hidden and unchecked", async () =>
    !(await s.ui()).gtpConsole.shown && (await s.windows()).some((w) => w.label === CONSOLE && w.visible === false));
  await openConsole();
  await clickInWindow(s, CONSOLE, await consoleControl("gtp.command", false));
  await s.input.text("protocol_version");
  await s.input.key("Return");
  await s.until("a fresh reply after the earlier command", async () => {
    const tail = (await s.ui()).gtpConsole.window?.tail ?? "";
    const sent = tail.lastIndexOf("> protocol_version");
    return sent >= 0 && tail.slice(0, sent).includes(`> ${COMMAND}`) && /\n =\d* 2\b/.test(tail.slice(sent));
  });
});
