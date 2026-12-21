import assert from "node:assert/strict";
import test from "node:test";
import type { ReadingMove, ReadingView } from "../src/contract/generated.ts";
import { product, setLanguage } from "../src/i18n/index.ts";
import { readingAction, readingActionKey, readingBoardSignature, readingChoices, readingSteps } from "../src/tsumego/reading.ts";
import { readingChoiceText } from "../src/tsumego/readingText.ts";

Object.assign(globalThis, { document: { documentElement: { lang: "" } } });

const former: ReadingMove = { point: { x: 1, y: 2 }, rank: 3, visits: 18, pv: [{ x: 1, y: 2 }], end: "Pass" };
const target: ReadingMove = { point: { x: 2, y: 3 }, rank: 5, visits: 20, pv: [{ x: 2, y: 3 }, { x: 2, y: 4 }], end: "Short" };
const engine: ReadingMove = { point: { x: 3, y: 3 }, rank: 0, visits: 200, pv: [{ x: 3, y: 3 }], end: "Illegal" };
const report: ReadingView = {
  version: "19", status: "Running", toPlay: "Black", remote: false, source: "KataGo", visits: 320,
  from: { x: 0, y: 1 }, to: { x: 5, y: 7 }, candidates: [target, engine], selected: former,
  pass: false, ranking: "Target",
};

test("a new target recommendation preserves both original engine rank and the prior selection", () => {
  setLanguage("EnUs");
  const choices = readingChoices(report);
  assert.deepEqual(choices.map(({ move, label, selected }) => [move.point, label, selected]), [
    [target.point, "A", false], [engine.point, "B", false], [former.point, null, true],
  ]);
  assert.match(readingChoiceText(choices[0], "C6"), /^A\s+C6.*Engine rank 6.*Target suggestion$/);
  assert.match(readingChoiceText(choices[2], "B7"), /^B7.*Previous selection$/);
  const refreshed = readingChoices({ ...report, candidates: [engine, former], ranking: "Ordinary" });
  assert.deepEqual(refreshed.filter((choice) => choice.selected).map((choice) => choice.label), ["B"]);
  assert.equal(refreshed.some((choice) => choice.target), false);
});

test("only the selected prefix controls numbered annotations, including a repeated intersection", () => {
  const selected = { ...target, pv: [...target.pv, target.point] };
  assert.deepEqual(readingSteps(selected.pv), [
    { point: target.point, numbers: [1, 3] }, { point: target.pv[1], numbers: [2] },
  ]);
  const preview = { ...report, selected };
  const nextReport = { ...preview, visits: 800, candidates: [{ ...target, visits: 400, pv: [target.point] }, engine] };
  assert.equal(readingBoardSignature(preview), readingBoardSignature(nextReport));
  assert.notEqual(readingBoardSignature(preview), readingBoardSignature({ ...nextReport, selected: engine }));
});

test("a press can stop across progress reports but cannot turn into a new request or trial", () => {
  assert.equal(readingAction("Running"), "StopReading");
  assert.equal(readingAction("Stopped"), "ReadPosition");
  for (const status of ["Offline", "Unsupported", "Busy", "Restoring", "NoMoves", "History", "Outside"] as const) {
    assert.equal(readingAction(status), null);
  }
  const stop = readingActionKey(report.version, "StopReading");
  const refreshed = { ...report, visits: 800 };
  assert.equal(stop, readingActionKey(refreshed.version, "StopReading"));
  assert.notEqual(stop, readingActionKey(refreshed.version, "ReadPosition"));
  assert.notEqual(stop, readingActionKey("20", "StopReading"));
  assert.notEqual(readingActionKey("19", "TryReading", target.point), readingActionKey("19", "TryReading", engine.point));
});

test("remote consent identifies the destination, visit target and data sent in every interface language", () => {
  const destination = "KataGo · example.invalid";
  for (const language of ["ZhCn", "ZhTw", "EnUs", "JaJp", "KoKr", "ThTh"] as const) {
    setLanguage(language);
    const text = product("readingConsentBody", destination);
    assert.ok(text.includes(destination), language);
    assert.match(text, /1,000/, language);
    assert.equal(text.split("\n\n").length, 3, language);
  }
  setLanguage("EnUs");
  assert.match(product("readingConsentBody", destination), /board size, stones, side to play, rules, komi, required move history, problem area and search parameters/);
});