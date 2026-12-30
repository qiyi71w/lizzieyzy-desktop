import assert from "node:assert/strict";
import { test } from "node:test";
import { setLanguage } from "../src/i18n/index.ts";
import { engineCopyProgress, engineImportCounts } from "../src/javaEngineText.ts";

Object.assign(globalThis, { document: { documentElement: {} } });

test("only progress for this import shows the object, byte amounts and a known percentage", () => {
  const copy = { plan: 17, object: "net.bin.gz", bytes: 1024, total: 4096, cancelling: false };
  assert.equal(engineCopyProgress(17, copy), "net.bin.gz · 1.0 KB / 4.0 KB · 25%");
  assert.equal(engineCopyProgress(18, copy), null);
  assert.equal(engineCopyProgress(17, { ...copy, plan: null }), null);
  assert.equal(engineCopyProgress(17, { ...copy, bytes: 0, total: 0 }), "net.bin.gz · 0 B / 0 B");
});

for (const language of ["ZhCn", "ZhTw", "EnUs", "JaJp", "KoKr", "ThTh"] as const) {
  test(language + " preview counts follow the draft; results count only saved identities", () => {
    setLanguage(language);
    const rows = [{ added_id: null, replaced_id: "old" }, { added_id: "new", replaced_id: null }, { added_id: null, replaced_id: null }];
    assert.deepEqual(engineImportCounts(rows, []).match(/\d+/g), ["0", "0", "3"]);
    const choices = [{ index: 0, replace_id: "old" }, { index: 1, replace_id: null }];
    assert.deepEqual(engineImportCounts(rows, choices).match(/\d+/g), ["1", "1", "1"]);
    assert.deepEqual(engineImportCounts(rows, choices.slice(0, 1)).match(/\d+/g), ["0", "1", "2"]);
    assert.deepEqual(engineImportCounts(rows).match(/\d+/g), ["1", "1", "1"]);
    assert.notEqual(engineImportCounts(rows, choices), engineImportCounts(rows));
  });
}
