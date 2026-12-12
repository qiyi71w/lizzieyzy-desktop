// 综合设置 while 野狐 AI 直连 has the engine (ui/src/engine/settingsSave.ts): what is sent, what
// is asked of analysis, and what becomes of a command the core refuses for it.
// Run with `npm test` (Node 22.18 or later runs the TypeScript directly).
import assert from "node:assert/strict";
import { test } from "node:test";
import type { Command, CommandResult } from "../src/contract/generated.ts";
import { holdAnalysis, SettingsSave, type Send } from "../src/engine/settingsSave.ts";

const FOX_REFUSED: CommandResult = { type: "Refused", message_key: "Fox.conflict" };
const playSound: Command = { type: "SetPlaySound", enabled: false };
const readKomi: Command = { type: "SetReadKomi", enabled: false };
const loadLast: Command = { type: "SetLoadSgfLast", enabled: true };

/** A core that answers each command type as `answers` says (Done otherwise) and records what it
 *  was sent and which refusals were left to it to show. */
function core(answers: Partial<Record<Command["type"], CommandResult | null>> = {}) {
  const sent: Command[] = [];
  const shown: string[] = [];
  const send: Send = async (command, presented) => {
    sent.push(command);
    const result = command.type in answers ? answers[command.type]! : ({ type: "Done" } as const);
    if (result?.type === "Refused" && !presented?.(result.message_key)) shown.push(result.message_key);
    return result;
  };
  return { sent, shown, send };
}

test("during 野狐直连 the dialog asks for no analysis pause on opening and takes none back on closing", async () => {
  const c = core({ HoldAnalysis: FOX_REFUSED });
  const release = await holdAnalysis(true, c.send);
  await release();
  assert.deepEqual(c.sent, []);
  assert.deepEqual(c.shown, []);
});

test("outside 野狐直连 the dialog pauses analysis on opening and resumes it on closing", async () => {
  const c = core();
  const release = await holdAnalysis(false, c.send);
  assert.deepEqual(c.sent, [{ type: "HoldAnalysis", held: true }]);
  await release();
  assert.deepEqual(c.sent, [{ type: "HoldAnalysis", held: true }, { type: "HoldAnalysis", held: false }]);
});

test("during 野狐直连 a group nobody edited is not sent, whatever it was sent for before", () => {
  const saving = new SettingsSave(true, core().send);
  // 网络代理 whose fields differ from the stored value without an edit; the analysis settings,
  // which every save used to send.
  assert.equal(saving.sends(false, true), false);
  assert.equal(saving.sends(true, true), true);
  assert.equal(saving.sends(true, false), true);
});

test("outside 野狐直连 a group is sent exactly when it was before", () => {
  const saving = new SettingsSave(false, core().send);
  assert.equal(saving.sends(false, true), true);
  assert.equal(saving.sends(true, false), false);
});

test("during 野狐直连 a refused command keeps its settings, shows nothing, and the save goes on", async () => {
  const c = core({ SetReadKomi: FOX_REFUSED, SetLoadSgfLast: FOX_REFUSED });
  const saving = new SettingsSave(true, c.send);
  assert.equal(await saving.send(readKomi, ["读取棋谱贴目"]), "kept");
  assert.equal(await saving.send(playSound, ["播放落子声"]), "saved");
  assert.equal(await saving.send(loadLast, ["打开后跳到最后一手", "读取棋谱贴目"]), "kept");
  assert.deepEqual(c.sent, [readKomi, playSound, loadLast]);
  assert.deepEqual(c.shown, []);
  assert.deepEqual(saving.kept, ["读取棋谱贴目", "打开后跳到最后一手"]);
});

test("during 野狐直连 another refusal and a failed command still stop the save", async () => {
  const c = core({ SetReadKomi: { type: "Refused", message_key: "LizzieFrame.waitEngineLoadingHint" }, SetLoadSgfLast: null });
  const saving = new SettingsSave(true, c.send);
  assert.equal(await saving.send(readKomi, ["读取棋谱贴目"]), "failed");
  assert.equal(await saving.send(loadLast, ["打开后跳到最后一手"]), "failed");
  assert.deepEqual(c.shown, ["LizzieFrame.waitEngineLoadingHint"]);
  assert.deepEqual(saving.kept, []);
});

test("outside 野狐直连 every command goes as before: a refusal is shown and stops the save", async () => {
  const c = core({ SetReadKomi: FOX_REFUSED });
  const saving = new SettingsSave(false, c.send);
  assert.equal(await saving.send(playSound, ["播放落子声"]), "saved");
  assert.equal(await saving.send(readKomi, ["读取棋谱贴目"]), "failed");
  assert.deepEqual(c.sent, [playSound, readKomi]);
  assert.deepEqual(c.shown, ["Fox.conflict"]);
  assert.deepEqual(saving.kept, []);
});

test("a refusal inside a resource command's result stops the save and is left to the field to show", async () => {
  const saved = { source: { type: "Auto" as const }, customPrefix: "" };
  const download: Command = { type: "Resource", op: { type: "SetDownloadSource", settings: { ...saved, source: { type: "GithubOnly" } }, expected: saved } };
  const refusedInside: CommandResult = { type: "Resource", result: { type: "Refused", message_key: "Network.downloadSourceChanged" } };
  for (const fox of [false, true]) {
    const c = core({ Resource: refusedInside });
    const saving = new SettingsSave(fox, c.send);
    assert.equal(await saving.send(download, ["下载源"]), "failed", `fox ${fox}`);
    assert.equal(saving.refused, "Network.downloadSourceChanged");
    assert.deepEqual(saving.kept, []);
    assert.equal(await saving.send(playSound, ["播放落子声"]), "saved");
    assert.equal(saving.refused, null, "a later command clears it");
  }
});
