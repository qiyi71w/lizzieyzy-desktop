// 文件 > 新建's records (ui/src/editing/newRecord.ts), the toolbar arrow's list and the Gomoku sizes
// the board size dialog takes; and how a 和棋归属 value leans (GLOSSARY.md 和棋归属: a draw counts
// 50−5N % for Black, so 50+5N % for White).
// Run with `npm test` (Node 22.18 or later runs the TypeScript directly).
import assert from "node:assert/strict";
import { test } from "node:test";
import { NEW_RECORD_MENU } from "../src/chrome/javaMenus.ts";
import { drawLean, gomokuSizeOk, NEW_RECORD_ITEMS, newRecordCommand } from "../src/editing/newRecord.ts";

test("each 新建 item makes its game type and rule at that game type's default size", () => {
  const made = NEW_RECORD_ITEMS.map((item) => [item.id, newRecordCommand(item, null)]);
  assert.deepEqual(made, [
    ["files.new-go", { op: "NewRecord", game_type: "Go", gomoku_rule: "Freestyle", size: null, confirmed: null }],
    ["files.new-gomoku-renju", { op: "NewRecord", game_type: "Gomoku", gomoku_rule: "Renju", size: null, confirmed: null }],
    ["files.new-gomoku-freestyle", { op: "NewRecord", game_type: "Gomoku", gomoku_rule: "Freestyle", size: null, confirmed: null }],
    ["files.new-gomoku-standard", { op: "NewRecord", game_type: "Gomoku", gomoku_rule: "Standard", size: null, confirmed: null }],
    ["files.new-gomoku-caro", { op: "NewRecord", game_type: "Gomoku", gomoku_rule: "Caro", size: null, confirmed: null }],
  ]);
  const target = { document: 3, revision: 7, node: 0 };
  assert.deepEqual(newRecordCommand(NEW_RECORD_ITEMS[1], target).confirmed, target);
});

test("文件 > 新建 lists Go, then the four Gomoku rules, then 其他棋盘大小…, each named by its item", () => {
  const shown = NEW_RECORD_MENU.map((node) => (node.t === "sep" ? "-" : `${node.id} ${node.key}`));
  const item = (k: number) => `${NEW_RECORD_ITEMS[k].id} product.${NEW_RECORD_ITEMS[k].key}`;
  assert.deepEqual(shown, [item(0), "-", item(1), item(2), item(3), item(4), "-", "files.new-other-size product.newOtherSize"]);
});

test("a new Gomoku record takes 15 to 20 lines", () => {
  for (const n of [15, 16, 19, 20]) assert.equal(gomokuSizeOk(n), true, `${n}`);
  for (const n of [0, 9, 14, 21, 15.5, NaN]) assert.equal(gomokuSizeOk(n), false, `${n}`);
});

test("和棋归属 leans to White above 0 and to Black below it, by 5 % a step", () => {
  assert.equal(drawLean(0), null);
  assert.deepEqual(drawLean(4), { side: "White", percent: 70 });
  assert.deepEqual(drawLean(-4), { side: "Black", percent: 70 });
  assert.deepEqual(drawLean(1), { side: "White", percent: 55 });
  assert.deepEqual(drawLean(10), { side: "White", percent: 100 });
  assert.deepEqual(drawLean(-10), { side: "Black", percent: 100 });
});
