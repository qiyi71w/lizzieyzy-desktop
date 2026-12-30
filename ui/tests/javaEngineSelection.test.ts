import assert from "node:assert/strict";
import { test } from "node:test";
import { setLanguage } from "../src/i18n/index.ts";
import { engineImportCounts } from "../src/javaEngineText.ts";

Object.assign(globalThis, { document: { documentElement: {} } });

for (const language of ["ZhCn", "ZhTw", "EnUs", "JaJp", "KoKr", "ThTh"] as const) {
  test(language + " preview counts follow the draft; results count only saved identities", () => {
    setLanguage(language);
    const rows = [{ added_id: null }, { added_id: "new-id" }, { added_id: null }];
    assert.deepEqual(engineImportCounts(rows, 0).match(/\d+/g), ["0", "3"]);
    assert.deepEqual(engineImportCounts(rows, 2).match(/\d+/g), ["2", "1"]);
    assert.deepEqual(engineImportCounts(rows).match(/\d+/g), ["1", "2"]);
    assert.notEqual(engineImportCounts(rows, 1), engineImportCounts(rows));
  });
}
