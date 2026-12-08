// The board synchronization tool the workbench offers follows the core's view (readboard.kind):
// Windows gets 棋盘同步工具 only, macOS and Linux 棋盘同步工具(简易版) only, in the 同步 menu, the
// bottom bar's 同步 popup, function search and Alt+O.
// Run with: npm test

import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { test } from "node:test";
import type { HelperKind } from "../src/contract/generated.ts";
import { JAVA_MENUS, type MenuNode } from "../src/chrome/javaMenus.ts";
import { LIVE_MENU } from "../src/online/liveMenu.ts";
import { toolEntryOffered, toolShortcut, toolWhen } from "../src/readboard/tool.ts";
import { tIn } from "../src/i18n/index.ts";

const catalog = JSON.parse(readFileSync(new URL("../../crates/lizzie-core/src/function_search/catalog.json", import.meta.url), "utf8")) as {
  entries: { id: string; title: string; path: string[] }[];
};

const TOOLS = ["sync.board", "menu.readBoardJava"];
const KINDS: [HelperKind, string][] = [["Native", "sync.board"], ["Simplified", "menu.readBoardJava"]];
const LANGUAGES = ["ZhCn", "ZhTw", "EnUs", "JaJp", "KoKr", "ThTh"] as const;

/** The board synchronization items a menu shows for `kind` (other conditions are not about the
 *  tool and do not hide these items). */
function shownTools(items: MenuNode[], kind: HelperKind | null): string[] {
  const shown: string[] = [];
  for (const node of items) {
    if (node.t === "sep") continue;
    if (node.id && TOOLS.includes(node.id) && toolWhen(node.when, kind) !== false) shown.push(node.id);
    shown.push(...shownTools(node.items ?? [], kind));
  }
  return shown;
}

const syncMenu = JAVA_MENUS.find((m) => m.key === "Menu.sync")!;

test("the 同步 menu and the bottom bar's 同步 popup show only the platform's tool", () => {
  for (const [kind, id] of KINDS) {
    assert.deepEqual(shownTools(syncMenu.items, kind), [id], `menu, ${kind}`);
    assert.deepEqual(shownTools(LIVE_MENU, kind), [id], `bottom bar, ${kind}`);
  }
  assert.deepEqual(shownTools(syncMenu.items, null), []);
  assert.deepEqual(shownTools(LIVE_MENU, null), []);
});

test("the simplified tool sits where the native one does, ahead of the menu's separator", () => {
  const ids = syncMenu.items.map((n) => (n.t === "sep" ? "sep" : n.id));
  assert.deepEqual(ids.slice(ids.indexOf("menu.ogsKifu"), ids.indexOf("menu.ogsKifu") + 4), ["menu.ogsKifu", "menu.readBoardJava", "sync.board", "sep"]);
});

test("function search lists only the platform's tool, every other function always", () => {
  for (const [kind, id] of KINDS) {
    const listed = catalog.entries.filter((e) => toolEntryOffered(e.id, kind)).map((e) => e.id);
    assert.deepEqual(listed.filter((e) => TOOLS.includes(e)), [id], kind);
    assert.equal(listed.length, catalog.entries.length - 1, kind);
  }
  const simplified = catalog.entries.find((e) => e.id === "menu.readBoardJava");
  assert.deepEqual(simplified?.path, ["Menu.sync", "Menu.readBoardJava"]);
});

test("Alt+O opens the platform's tool, and nothing without one", () => {
  for (const [kind, id] of KINDS) assert.equal(toolShortcut(kind), id);
  assert.equal(toolShortcut(null), null);
});

test("the simplified tool's menu, bottom-bar and search texts exist in every language", () => {
  const expected = { ZhCn: "棋盘同步工具(简易版)", EnUs: "Board synchronization tool(Simplified)", JaJp: "碁盤同期ツール (簡易版)", KoKr: "바둑판 동기화 도구(간단한)" } as const;
  for (const language of LANGUAGES) {
    for (const key of ["Menu.readBoardJava", "BottomToolbar.syncBoardJava", "FunctionSearch.aliases.menu.readBoardJava", "FunctionSearch.description.menu.readBoardJava"]) {
      assert.notEqual(tIn(language, key), key, `${key} in ${language}`);
    }
    if (language in expected) assert.equal(tIn(language, "Menu.readBoardJava"), expected[language as keyof typeof expected], language);
  }
  // Traditional Chinese is translated, not Java's Simplified text.
  assert.equal(tIn("ZhTw", "Menu.readBoardJava"), "棋盤同步工具(簡易版)");
});

test("the readboard update confirmation uses LizzieYzy Next and keeps the version placeholder in every language", () => {
  for (const language of LANGUAGES) {
    const message = tIn(language, "ReadBoard.updateInstallConfirmMessage");
    assert.ok(message.includes("LizzieYzy Next"), `${language}: ${message}`);
    assert.ok(!message.includes("LizzieYzy-Next"), `${language}: ${message}`);
    assert.equal(message.match(/%s/g)?.length, 1, `${language}: ${message}`);
  }
});
