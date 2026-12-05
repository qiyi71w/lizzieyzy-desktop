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
import { productIn } from "../src/i18n/index.ts";
import "../src/availability/text.ts";

interface Judgements {
  /** Toolbar controls that are no menu item or function search target. */
  toolbarOnly: string[];
  /** Functions every 棋类 can use. */
  everywhere: string[];
}

const judgements = JSON.parse(readFileSync(new URL("./featureAvailability.json", import.meta.url), "utf8")) as Judgements;
const catalog = JSON.parse(readFileSync(new URL("../../crates/lizzie-core/src/function_search/catalog.json", import.meta.url), "utf8")) as { entries: { id: string }[] };

/** Every command and menu item: function search's targets, the menus' items and submenus (by
 *  Java action id, or resource key where Java gave none) and the toolbar-only controls. */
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

test("the spec's greyed features are in the table; 规则 and the analyses that read only win rates are not", () => {
  const features = new Set(FEATURE_AVAILABILITY.map((row) => row.feature));
  for (const feature of ["AiCoach", "AiCommentary", "OnlineKifu", "FoxAi", "StrengthEstimate", "Tsumego", "KataEstimate", "FinalScore", "Hawkeye", "Contribution", "Ladder"]) {
    assert.ok(features.has(feature), feature);
  }
  for (const id of ["engine.rules", "auto-analysis", "batch-analysis", "batch-deep-analysis", "whole-game-deep-analysis", "whole-game-lightning-overview", "partial-lightning-analysis", "all-branches-lightning-analysis", "files.new", "sync.board"]) {
    assert.ok(everywhere.has(id), id);
  }
});

test("the Go-only settings carry their tag in every language", () => {
  assert.deepEqual(Object.keys(SETTING_GAME_TYPES).sort(), ["config.kifu.read-komi", "config.pv.remove-dead", "config.theme.score-blunders", "config.theme.score-color"]);
  for (const target of Object.keys(SETTING_GAME_TYPES)) assert.ok(catalog.entries.some((e) => e.id === target), target);
  for (const language of LANGUAGES) {
    for (const key of ["goOnlyTag", "gomokuOnlyTag"]) assert.notEqual(productIn(language, key), key, `${key} in ${language}`);
  }
});
