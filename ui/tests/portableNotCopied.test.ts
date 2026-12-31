// The notice after the portable first-start copy (ui/src/portableNotCopiedText.ts): only when the
// copy left entries behind, then naming each one with why, in every language. The core hands the
// list to the interface once (portable_data.rs). Run with `npm test`.
import assert from "node:assert/strict";
import { test } from "node:test";
import type { PortableNotCopiedView } from "../src/contract/generated.ts";
import { setLanguage } from "../src/i18n/index.ts";
import { notCopiedNotice } from "../src/portableNotCopiedText.ts";

// setLanguage also sets the document language.
Object.assign(globalThis, { document: { documentElement: {} } });

const LANGUAGES = ["ZhCn", "ZhTw", "EnUs", "JaJp", "KoKr", "ThTh"] as const;
const ENTRIES: PortableNotCopiedView[] = [
  { path: "/home/u/.local/share/cn.lizzieyzy.desktop/linked-games", why: "Link" },
  { path: "C:\\Users\\u\\AppData\\Roaming\\cn.lizzieyzy.desktop\\save\\game1.sgf", why: "KeptByMove" },
];

test("a copy that brought everything says nothing", () => {
  assert.equal(notCopiedNotice([]), null);
});

test("each entry left behind is named with why, in every language", () => {
  for (const language of LANGUAGES) {
    setLanguage(language);
    const notice = notCopiedNotice(ENTRIES);
    assert.ok(notice, language);
    assert.ok(notice.title && notice.intro.includes("user-data"), `${language}: ${notice.intro}`);
    assert.equal(notice.lines.length, ENTRIES.length);
    for (const [i, line] of notice.lines.entries()) {
      assert.ok(line.includes(ENTRIES[i].path) && !line.includes("{"), `${language}: ${line}`);
    }
    assert.notEqual(notice.lines[0].replace(ENTRIES[0].path, ""), notice.lines[1].replace(ENTRIES[1].path, ""), `${language}: one reason per kind`);
  }
});
