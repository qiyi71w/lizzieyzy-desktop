// 权重管理's custom weights: a refused import reads in the interface's language and names the formats
// 导入自定义权重 takes, and a weight shows an architecture only when the list or the file gives one.
// Run with `npm test`.
import assert from "node:assert/strict";
import { test } from "node:test";
import { setLanguage } from "../src/i18n/index.ts";
import { resourceText } from "../src/setup/setupText.ts";
import { architectureBadge, architectureName, customArchitecture } from "../src/setup/weightText.ts";

// setLanguage also sets the document language.
Object.assign(globalThis, { document: { documentElement: {} } });

const LANGUAGES = ["ZhCn", "ZhTw", "EnUs", "JaJp", "KoKr", "ThTh"] as const;

test("a refused weight import reads in each language and names the three formats the import dialog offers", () => {
  const texts = LANGUAGES.map((language) => {
    setLanguage(language);
    return resourceText("AutoSetup.weightUnsupported");
  });
  for (const [i, text] of texts.entries()) {
    assert.notEqual(text, "AutoSetup.weightUnsupported", LANGUAGES[i]);
    for (const format of [".bin.gz", ".txt.gz", ".onnx"]) assert.ok(text.includes(format), `${LANGUAGES[i]}: ${text}`);
  }
  assert.equal(new Set(texts).size, LANGUAGES.length, "each language has its own text");
});

test("an .onnx weight whose file tells no model shows no architecture", () => {
  const architecture = customArchitecture({ modelName: null });
  assert.equal(architecture, null);
  assert.equal(architectureBadge(architecture), null);
});

test("a weight whose header names its model, or the official list's, keeps its architecture", () => {
  const residual = customArchitecture({ modelName: "kata1-b18c384nbt-s9996604416-d4316597426" });
  const transformer = customArchitecture({ modelName: "kata1-tf3-b11c768-s11001M-d5973M" });
  assert.deepEqual([architectureBadge(residual), residual && architectureName(residual)], ["CNN", "CNN"]);
  assert.deepEqual([architectureBadge(transformer), transformer && architectureName(transformer)], ["TF", "Transformer"]);
  assert.equal(architectureBadge("residual"), "CNN");
  assert.equal(architectureBadge("transformer"), "TF");
});
