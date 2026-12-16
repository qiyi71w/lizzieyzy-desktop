// A record opened through the file chooser gets one more move and is written with 文件 > 另存为
// through the native save chooser: the file holds that move and the record is saved. Another move
// then leaves it unsaved, and the window bar's close control ends the application at once: like
// Java, closing asks nothing and the exit automatic save (自动存档, on by default) keeps the record
// with both moves in the automatic slot, while the saved file keeps only the first. The
// application exits cleanly, leaving none of its processes.

import { existsSync, readFileSync } from "node:fs";
import { join } from "node:path";
import type { Point, WorkbenchView } from "../../ui/src/contract/generated.ts";
import { boardClientPoint, isFree, sgfPoint } from "../harness/board.ts";
import { scenario } from "../harness/scenario.ts";
import type { Session } from "../harness/session.ts";

/** A 61-move record of the core tests. */
const RECORD = "crates/lizzie-core/tests/fixtures/strength/seed12-kata-61.sgf";
const FILE = "seed12-kata-61.sgf";
const MOVES = 61;
const SAVED = "edited.sgf";
/** Points to play, the first free ones taken. */
const POINTS: Point[] = [
  { x: 9, y: 9 },
  { x: 0, y: 0 },
  { x: 18, y: 18 },
  { x: 0, y: 18 },
  { x: 18, y: 0 },
  { x: 9, y: 0 },
];
/** The exit automatic save's slot record (Java's `save/autoGame1.sgf`), in the data folder. */
const AUTO_SLOT = [".local", "share", "cn.lizzieyzy.desktop", "save", "autoGame1.sgf"];

/** Plays the first free point at the current move by a click; returns the move as SGF (`;W[jj]`). */
async function playFree(s: Session, view: WorkbenchView, skip: Point[]): Promise<{ point: Point; sgf: string }> {
  const point = POINTS.find((p) => isFree(view, p) && !skip.some((q) => q.x === p.x && q.y === p.y));
  if (!point) throw new Error("no free point to play");
  const color = view.position.to_play === "Black" ? "B" : "W";
  const move = view.position.move_number + 1;
  await s.input.clickAt(boardClientPoint((await s.observe()).ui, point));
  await s.waitFor(`move ${move} played at ${sgfPoint(point)}, the record unsaved`, (o) => {
    const last = o.view.position.last_action?.point;
    return o.view.position.move_number === move && last?.x === point.x && last.y === point.y && o.view.document.unsaved && o.ui.view?.node === o.view.position.node;
  });
  return { point, sgf: `;${color}[${sgfPoint(point)}]` };
}

scenario("save as through the file chooser and close with changes", {}, async (s) => {
  const record = s.fixture(RECORD);
  await s.input.click("Menu.fileMenu");
  await s.input.click("Menu.open");
  await s.input.chooseFile(record);
  await s.waitFor(`${FILE} open`, (o) => o.view.document.file_name === FILE && o.view.position.line_end === MOVES && o.ui.view?.document === o.view.document.id);
  await s.input.key("End");
  const end = await s.waitFor(`at move ${MOVES}`, (o) => o.view.position.move_number === MOVES && o.ui.view?.node === o.view.position.node && o);

  const first = await playFree(s, end.view, []);
  const path = join(s.dir, "records", SAVED);
  await s.input.click("Menu.fileMenu");
  await s.input.click("Menu.saveAs");
  await s.input.chooseFile(path);
  await s.waitFor(`saved as ${SAVED}: the record belongs to it and is saved, the title shows it`, (o) =>
    o.view.document.file_name === SAVED && !o.view.document.unsaved && o.ui.windowBar.game.includes(SAVED) && existsSync(path));
  const written = readFileSync(path, "utf8");
  if (!written.includes(first.sgf)) throw new Error(`${SAVED} does not hold the new move ${first.sgf}`);

  const second = await playFree(s, (await s.observe()).view, [first.point]);
  // The page errors as they stand before the application goes.
  const before = await s.observe();
  if (before.ui.dialogs.length) throw new Error(`a dialog is open before closing: ${before.ui.dialogs.map((d) => d.title).join(", ")}`);
  await s.input.click("window.close");
  // No prompt holds the exit: the application ends by itself, with all its processes.
  const exit = await s.appEnded("closing the main window with unsaved changes");
  if (exit !== "exit code 0") throw new Error(`the application ended with ${exit}`);

  if (readFileSync(path, "utf8") !== written) throw new Error(`${SAVED} changed on closing`);
  const slot = join(s.home, ...AUTO_SLOT);
  const kept = existsSync(slot) ? readFileSync(slot, "utf8") : "";
  if (!kept.includes(first.sgf) || !kept.includes(second.sgf)) {
    throw new Error(`the exit automatic save does not hold both moves ${first.sgf} ${second.sgf} (${existsSync(slot) ? "slot written" : "no slot"})`);
  }
});
