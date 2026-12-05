// 功能可用性表 completeness (a Go-invariance gate): every command and menu item has a 棋类
// judgement. A function is either an entry of a feature the core's table lists
// (crates/lizzie-core/src/availability.rs, exported as FEATURE_AVAILABILITY), or judged available
// on every 棋类 in featureAvailability.json. A function added later without a judgement fails
// here, so a feature that depends on Go cannot stay usable on a 五子棋 record unnoticed.
// Run with: npm test

import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { test } from "node:test";
import { FEATURE_AVAILABILITY } from "../src/contract/generated.ts";
import { JAVA_MENUS, type MenuNode } from "../src/chrome/javaMenus.ts";
import { unavailableReason } from "../src/availability/table.ts";
import { SETTING_GAME_TYPES } from "../src/availability/settingTags.ts";
import { BOTTOM_BAR_FUNCTIONS, bottomBarReason, moreId, type BottomBarName } from "../src/chrome/bottombarFunctions.ts";
import { productIn, tIn } from "../src/i18n/index.ts";
import "../src/availability/text.ts";

interface Judgements {
  /** Toolbar controls that are no menu item or function search target. */
  toolbarOnly: string[];
  /** Functions every 棋类 can use. */
  everywhere: string[];
}

const judgements = JSON.parse(readFileSync(new URL("./featureAvailability.json", import.meta.url), "utf8")) as Judgements;
const catalog = JSON.parse(readFileSync(new URL("../../crates/lizzie-core/src/function_search/catalog.json", import.meta.url), "utf8")) as { entries: { id: string }[] };

const BOTTOM_BAR = Object.keys(BOTTOM_BAR_FUNCTIONS) as BottomBarName[];

/** Every command and menu item: function search's targets, the menus' items and submenus (by
 *  Java action id, or resource key where Java gave none), the toolbar-only controls, and each
 *  bottom-bar button with its 更多 item: by the function it performs, or by its own 更多 id
 *  where it performs none. */
function functions(): Set<string> {
  const ids = new Set<string>(catalog.entries.map((e) => e.id));
  const walk = (items: MenuNode[]) => {
    for (const node of items) {
      if (node.t === "sep") continue;
      ids.add(node.id ?? node.key);
      walk(node.items ?? []);
    }
  };
  for (const menu of JAVA_MENUS) walk(menu.items);
  for (const id of judgements.toolbarOnly) ids.add(id);
  for (const name of BOTTOM_BAR) ids.add(BOTTOM_BAR_FUNCTIONS[name] ?? moreId(name));
  return ids;
}

const registered = new Set(FEATURE_AVAILABILITY.flatMap((row) => row.functions));
const everywhere = new Set(judgements.everywhere);
const LANGUAGES = ["ZhCn", "ZhTw", "EnUs", "JaJp", "KoKr", "ThTh"] as const;

test("every command and menu item is judged once: in the table or available on every game type", () => {
  const all = functions();
  const unjudged = [...all].filter((id) => !registered.has(id) && !everywhere.has(id));
  assert.deepEqual(unjudged, [], "functions without a 棋类 judgement: register them in crates/lizzie-core/src/availability.rs or list them in featureAvailability.json");
  const twice = [...registered].filter((id) => everywhere.has(id));
  assert.deepEqual(twice, [], "functions judged both ways");
  const stale = [...registered, ...everywhere].filter((id) => !all.has(id));
  assert.deepEqual(stale, [], "judged functions that no longer exist");
});

test("on a Go record every function is available", () => {
  for (const id of functions()) assert.equal(unavailableReason(id, "Go"), null, id);
});

test("on a Gomoku record the table's functions are unavailable with their reason, in every language", () => {
  for (const row of FEATURE_AVAILABILITY) {
    for (const id of row.functions) {
      const reason = unavailableReason(id, "Gomoku");
      assert.ok(reason, `${row.feature}: ${id}`);
      for (const language of LANGUAGES) {
        const text = productIn(language, reason.key);
        assert.ok(text && text !== reason.key, `${reason.key} in ${language}`);
      }
    }
  }
  for (const id of everywhere) assert.equal(unavailableReason(id, "Gomoku"), null, id);
});

test("each bottom-bar button and its 更多 item give the core's reason on a Gomoku record and none on a Go record", () => {
  const coreReason = (id: string | null) => FEATURE_AVAILABILITY.find((row) => id !== null && row.functions.includes(id))?.unavailable.Gomoku ?? null;
  for (const name of BOTTOM_BAR) {
    assert.equal(bottomBarReason(name, "Go"), null, name);
    assert.equal(bottomBarReason(name, "Gomoku")?.key ?? null, coreReason(BOTTOM_BAR_FUNCTIONS[name]), name);
  }
  // The greyed features the bar reaches: 超级鹰眼, Kata形势 and 终局点目.
  for (const name of ["badMoves", "kataEstimate", "finalScore"] as const) assert.ok(bottomBarReason(name, "Gomoku"), name);
});

test("the spec's greyed features are in the table; 规则 and the analyses that read only win rates are not", () => {
  const features = new Set(FEATURE_AVAILABILITY.map((row) => row.feature));
  for (const feature of ["AiCoach", "AiCommentary", "OnlineKifu", "FoxAi", "StrengthEstimate", "Tsumego", "KataEstimate", "FinalScore", "Hawkeye", "Contribution", "Ladder"]) {
    assert.ok(features.has(feature), feature);
  }
  for (const id of ["engine.rules", "auto-analysis", "batch-analysis", "batch-deep-analysis", "whole-game-deep-analysis", "whole-game-lightning-overview", "partial-lightning-analysis", "all-branches-lightning-analysis", "files.new", "sync.board"]) {
    assert.ok(everywhere.has(id), id);
  }
});

test("the settings of one 棋类 carry their tag in every language", () => {
  const of = (gameType: string) => Object.keys(SETTING_GAME_TYPES).filter((target) => SETTING_GAME_TYPES[target] === gameType).sort();
  assert.deepEqual(of("Go"), ["config.kifu.read-komi", "config.pv.remove-dead", "config.theme.score-blunders", "config.theme.score-color"]);
  for (const target of of("Go")) assert.ok(catalog.entries.some((e) => e.id === target), target);
  assert.deepEqual(of("Gomoku"), ["config.play.opening-library"]);
  // Function search finds each of them (a 对局与操作 setting for 开局库) by its name in every language,
  // and on either 棋类 it can be reached.
  const settings = catalog.entries as { id: string; section: string | null; title: string }[];
  for (const target of [...of("Go"), ...of("Gomoku")]) {
    const entry = settings.find((e) => e.id === target);
    assert.ok(entry?.section, `${target} is a settings entry of the search catalog`);
    for (const language of LANGUAGES) assert.notEqual(tIn(language, entry.title), entry.title, `${entry.title} in ${language}`);
    for (const gameType of ["Go", "Gomoku"] as const) assert.equal(unavailableReason(target, gameType), null, `${target} on ${gameType}`);
  }
  assert.equal(settings.find((e) => e.id === "config.play.opening-library")?.section, "play");
  for (const language of LANGUAGES) {
    for (const key of ["goOnlyTag", "gomokuOnlyTag"]) assert.notEqual(productIn(language, key), key, `${key} in ${language}`);
  }
});
