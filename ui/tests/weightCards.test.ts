// 权重管理's recommendation cards read their title and note from the catalog entry, so they stay
// right when the recommended-weight update puts another network in the default entry or points the
// default at another tier's entry. The spelled-out titles are checked on a sample catalog the test
// controls; the shipped catalog, which the weekly update may change, is checked against its own
// entries. Run with `npm test`.
import assert from "node:assert/strict";
import { test } from "node:test";
import embedded from "../../crates/lizzie-core/resources/catalog.json" with { type: "json" };
import { product, registerProduct, setLanguage } from "../src/i18n/index.ts";
import { recommendationHint, recommendationTitle, WEIGHT_TEXT, type CardModel } from "../src/setup/weightText.ts";

// setLanguage also sets the document language.
Object.assign(globalThis, { document: { documentElement: {} } });
registerProduct(WEIGHT_TEXT);

type Catalog = { defaultModelId: string; models: Record<string, CardModel> };
/** The three recommendation cards in the core's order; the default model's card is the recommended one. */
const CARDS = ["b10-balanced", "b11-flagship", "b10-lightweight"];
const titles = (catalog: Catalog) => CARDS.map((id) => recommendationTitle(product, catalog.models[id], id === catalog.defaultModelId));

/** The catalog as shipped with its 11B recommended weight, reduced to what the cards read. */
const sample = (): Catalog => ({
  defaultModelId: "b11-flagship",
  models: {
    "b10-balanced": { architecture: "transformer", displayFamily: "10B", tier: "balanced" },
    "b11-flagship": { architecture: "transformer", displayFamily: "11B", tier: "strongest" },
    "b10-lightweight": { architecture: "transformer", displayFamily: "10B", tier: "lightweight" },
  },
});

test("the 11B recommended weight: its card is marked", () => {
  setLanguage("ZhCn");
  assert.deepEqual(titles(sample()), ["Transformer 10B 速度均衡", "Transformer 11B 棋力优先（推荐）", "Transformer 10B 轻量快速"]);
});

test("a residual b18 network put in the default entry: its card names CNN 18B and keeps its tier and the mark", () => {
  const catalog = sample();
  // What the update writes into the entry (architecture and family from the network's name).
  Object.assign(catalog.models[catalog.defaultModelId], { architecture: "residual", displayFamily: "18B" });
  setLanguage("ZhCn");
  assert.deepEqual(titles(catalog), ["Transformer 10B 速度均衡", "CNN 18B 棋力优先（推荐）", "Transformer 10B 轻量快速"]);
  setLanguage("EnUs");
  assert.deepEqual(titles(catalog), ["Transformer 10B balanced speed", "CNN 18B strength first (recommended)", "Transformer 10B lightweight fast"]);
});

test("the default pointed at the b10 entry: the mark moves to that card, the 11B card loses it", () => {
  const catalog = sample();
  catalog.defaultModelId = "b10-balanced";
  setLanguage("ZhCn");
  assert.deepEqual(titles(catalog), ["Transformer 10B 速度均衡（推荐）", "Transformer 11B 棋力优先", "Transformer 10B 轻量快速"]);
  setLanguage("JaJp");
  assert.equal(titles(catalog)[0], "Transformer 10B 速度バランス（おすすめ）");
});

test("the shipped catalog: each card names its entry's architecture, family and tier, and only the default's card is marked", () => {
  const catalog = embedded as unknown as Catalog;
  const architecture: Record<string, string> = { transformer: "Transformer", residual: "CNN" };
  const tier: Record<string, string> = { strongest: "棋力优先", balanced: "速度均衡", lightweight: "轻量快速" };
  setLanguage("ZhCn");
  const expected = CARDS.map((id) => {
    const model = catalog.models[id];
    const title = `${architecture[model.architecture]} ${model.displayFamily} ${tier[model.tier]}`;
    return id === catalog.defaultModelId ? `${title}（推荐）` : title;
  });
  assert.deepEqual(titles(catalog), expected);
});

test("the notes say each tier's trade-off without naming a network family", () => {
  for (const language of ["ZhCn", "ZhTw", "EnUs", "JaJp", "KoKr", "ThTh"] as const) {
    setLanguage(language);
    const notes = CARDS.map((id) => recommendationHint(product, sample().models[id]));
    assert.equal(new Set(notes).size, 3, language);
    for (const note of notes) assert.doesNotMatch(note, /\bB?1[01]B?\b/, `${language}: ${note}`);
  }
});
