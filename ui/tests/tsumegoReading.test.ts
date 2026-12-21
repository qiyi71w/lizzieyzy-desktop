import assert from "node:assert/strict";
import test from "node:test";
import type { ImportReadingView, ReadingMove, ReadingView } from "../src/contract/generated.ts";
import { product, setLanguage } from "../src/i18n/index.ts";
import { readingAction, readingActionKey, readingBoardSignature, readingChoices, readingReplyChoices, readingRequestKey, readingSelectionKey, readingSteps } from "../src/tsumego/reading.ts";
import { importReadingSummary, readingChoiceText } from "../src/tsumego/readingText.ts";

Object.assign(globalThis, { document: { documentElement: { lang: "" } } });

const former: ReadingMove = { point: { x: 1, y: 2 }, rank: 3, visits: 18, pv: [{ x: 1, y: 2 }], end: "Pass" };
const target: ReadingMove = { point: { x: 2, y: 3 }, rank: 5, visits: 20, pv: [{ x: 2, y: 3 }, { x: 2, y: 4 }], end: "Short" };
const engine: ReadingMove = { point: { x: 3, y: 3 }, rank: 0, visits: 200, pv: [{ x: 3, y: 3 }], end: "Illegal" };
const report: ReadingView = {
  version: "19", status: "Running", toPlay: "Black", remote: false, source: "KataGo", visits: 320,
  from: { x: 0, y: 1 }, to: { x: 5, y: 7 }, candidates: [target, engine], selected: former,
  pass: false, ranking: "Target", budget: 1_000, afterFirst: false, replies: [], reply: null,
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

test("a reply selection and a prefixed search cannot migrate to another first move", () => {
  const reading: ReadingView = { ...report, status: "Complete", afterFirst: true, replies: [engine], reply: target };
  const changed = { ...reading, selected: engine };
  const staleReply = readingSelectionKey(reading, "SelectReply", engine.point);
  assert.notEqual(staleReply, readingSelectionKey(changed, "SelectReply", engine.point));
  const replies = { op: "ReadReplies" } as const;
  const deepen = { op: "DeepRead", visits: 5_000, afterFirst: true } as const;
  assert.equal(readingRequestKey(reading, replies), "");
  assert.notEqual(readingRequestKey({ ...reading, afterFirst: false }, replies),
    readingRequestKey({ ...changed, afterFirst: false }, replies));
  const start = readingRequestKey(reading, deepen);
  assert.notEqual(start, readingRequestKey(reading, { ...deepen, visits: 20_000 }));
  assert.notEqual(start, readingRequestKey(reading, { ...deepen, afterFirst: false }));
  assert.equal(readingRequestKey({ ...reading, status: "Running" }, deepen), "");
  assert.equal(readingRequestKey({ ...reading, selected: null }, replies), "");
});

test("reply reorder retains the selected coordinate and a changed reply repaints the same first move", () => {
  const prefix: ReadingView = { ...report, afterFirst: true, replies: [engine], reply: target,
    selected: { ...former, pv: [former.point, ...target.pv] } };
  const choices = readingReplyChoices(prefix);
  assert.deepEqual(choices.map(({ move, label, selected }) => [move.point, label, selected]), [
    [engine.point, "A", false], [target.point, null, true],
  ]);
  const reordered = { ...prefix, replies: [target, engine] };
  assert.equal(readingReplyChoices(reordered)[0].selected, true);
  assert.equal(readingBoardSignature(prefix), readingBoardSignature(reordered));
  const next = { ...reordered, reply: engine, selected: { ...former, pv: [former.point, ...engine.pv] } };
  assert.notEqual(readingBoardSignature(prefix), readingBoardSignature(next));
});

test("remote consent identifies the destination, visit target and data sent in every interface language", () => {
  const destination = "KataGo · example.invalid";
  for (const language of ["ZhCn", "ZhTw", "EnUs", "JaJp", "KoKr", "ThTh"] as const) {
    setLanguage(language);
    const start = product("readingAfterFirst", "C6");
    const text = product("readingConsentBody", destination, start, product("readingVisitTarget", 50_000));
    assert.ok(text.includes(destination) && text.includes(start), language);
    assert.match(text, /50,000/, language);
    assert.equal(text.split("\n\n").length, 3, language);
  }
  setLanguage("EnUs");
  const consent = product("readingConsentBody", destination, product("readingCurrent"), product("readingVisitTarget", 1_000));
  assert.match(consent, /board size, stones, side to play, rules, komi, required move history, problem area and search parameters/);
  assert.match(consent, /Charges may apply.*does not cap charges/);
});

test("the import summary distinguishes remote, local and unverified destinations without inferring authorization", () => {
  const destination = "KataGo · example.invalid";
  const remoteOff: ImportReadingView = { destination, version: "1", local: true, remote: false, automatic: false, canSkip: false, changed: false };
  for (const language of ["ZhCn", "ZhTw", "EnUs", "JaJp", "KoKr", "ThTh"] as const) {
    setLanguage(language);
    const on = importReadingSummary({ ...remoteOff, remote: true, automatic: true });
    const off = importReadingSummary(remoteOff);
    assert.ok(on.includes(destination) && off.includes(destination), language);
    assert.notEqual(on, off, language);
    assert.ok(product("importReadingRemoteConsent", destination).includes(destination), language);
    assert.match(product("importReadingRemoteConsent", destination), /1,?000/, language);
  }
  setLanguage("EnUs");
  assert.match(importReadingSummary({ ...remoteOff, remote: true }), /will not start reading/);
  assert.match(importReadingSummary({ ...remoteOff, destination: "", automatic: true }), /Local KataGo will read/);
  assert.match(importReadingSummary({ ...remoteOff, destination: null }), /No verified reading destination/);
  const consent = product("importReadingRemoteConsent", destination);
  assert.match(consent, /once per problem/);
  assert.match(consent, /but not the image/);
  assert.match(consent, /does not cap charges/);
  assert.match(consent, /cannot recall sent data/);
});