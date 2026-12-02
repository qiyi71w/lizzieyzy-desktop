// 权重管理's recommendation cards read their title and note from the catalog entry, so they stay
// right when the recommended-weight update puts another network in the default entry or points the
// default at another tier's entry. Run with `npm test`.
import assert from "node:assert/strict";
import { test } from "node:test";
import embedded from "../../crates/lizzie-core/resources/catalog.json" with { type: "json" };
import { product, registerProduct, setLanguage } from "../src/i18n/index.ts";
import { recommendationHint, recommendationTitle, WEIGHT_TEXT, type CardModel } from "../src/setup/weightText.ts";

// setLanguage also sets the document language.
Object.assign(globalThis, { document: { documentElement: {} } });
registerProduct(WEIGHT_TEXT);

type Catalog = { defaultModelId: string; models: Record<string, CardModel & { fileName: string }> };
/** The three recommendation cards in the core's order; the default model's card is the recommended one. */
const CARDS = ["b10-balanced", "b11-flagship", "b10-lightweight"];
const titles = (catalog: Catalog) => CARDS.map((id) => recommendationTitle(product, catalog.models[id], id === catalog.defaultModelId));
const copy = (): Catalog => structuredClone(embedded) as unknown as Catalog;

test("the shipped catalog: the 11B card is the recommended one", () => {
  setLanguage("ZhCn");
  assert.deepEqual(titles(copy()), ["Transformer 10B 速度均衡", "Transformer 11B 棋力优先（推荐）", "Transformer 10B 轻量快速"]);
});

test("a residual b18 network put in the default entry: its card names CNN 18B and keeps its tier and the mark", () => {
  const catalog = copy();
  // What the update writes into the entry (architecture and family from the network's name).
  Object.assign(catalog.models[catalog.defaultModelId], { fileName: "kata1-b18c384nbt-s9996604416-d4316597426.bin.gz", architecture: "residual", displayFamily: "18B" });
  setLanguage("ZhCn");
  assert.deepEqual(titles(catalog), ["Transformer 10B 速度均衡", "CNN 18B 棋力优先（推荐）", "Transformer 10B 轻量快速"]);
  setLanguage("EnUs");
  assert.deepEqual(titles(catalog), ["Transformer 10B balanced speed", "CNN 18B strength first (recommended)", "Transformer 10B lightweight fast"]);
});

test("the default pointed at the b10 entry: the mark moves to that card, the 11B card loses it", () => {
  const catalog = copy();
  catalog.defaultModelId = "b10-balanced";
  setLanguage("ZhCn");
  assert.deepEqual(titles(catalog), ["Transformer 10B 速度均衡（推荐）", "Transformer 11B 棋力优先", "Transformer 10B 轻量快速"]);
  setLanguage("JaJp");
  assert.equal(titles(catalog)[0], "Transformer 10B 速度バランス（おすすめ）");
});

test("the notes say each tier's trade-off without naming a network family", () => {
  for (const language of ["ZhCn", "ZhTw", "EnUs", "JaJp", "KoKr", "ThTh"] as const) {
    setLanguage(language);
    const notes = CARDS.map((id) => recommendationHint(product, copy().models[id]));
    assert.equal(new Set(notes).size, 3, language);
    for (const note of notes) assert.doesNotMatch(note, /\bB?1[01]B?\b/, `${language}: ${note}`);
  }
});
