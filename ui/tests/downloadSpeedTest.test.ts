// Frontend helpers for manual download speed test (ui/src/engine/downloadSource.ts):
// destination preview matching core mode limits, metric formatting and failure messages.
// Run with `npm test`.
import assert from "node:assert/strict";
import { test } from "node:test";
import type { DownloadSite, SpeedTestEntry } from "../src/contract/generated.ts";
import { setLanguage } from "../src/i18n/index.ts";
import {
  formatSpeed,
  formatTtfb,
  speedTestEntryChoice,
  speedTestEntryMatchesDraft,
  speedTestFailureText,
  speedTestPlan,
  speedTestTargetSelectValue,
} from "../src/engine/downloadSource.ts";

const LANGUAGES = ["ZhCn", "ZhTw", "EnUs", "JaJp", "KoKr", "ThTh"] as const;
Object.assign(globalThis, { document: { documentElement: {} } });

const SITES: DownloadSite[] = [
  { id: "alpha", name: "Alpha", prefix: "https://alpha.test/" },
  { id: "beta", name: "Beta", prefix: "https://beta.test/gh/" },
];

test("speedTestPlan honours mode limits and blocks invalid custom or unavailable site", () => {
  setLanguage("EnUs");
  assert.deepEqual(
    speedTestPlan({ source: { type: "GithubOnly" }, customPrefix: "https://custom.test/" }, SITES),
    { targets: ["GitHub (github.com)"], githubOnly: true, blocked: null },
  );
  assert.deepEqual(
    speedTestPlan({ source: { type: "Auto" }, customPrefix: "https://custom.test/" }, SITES),
    {
      targets: ["GitHub (github.com)", "Alpha (https://alpha.test)", "Beta (https://beta.test/gh)"],
      githubOnly: false,
      blocked: null,
    },
  );
  assert.deepEqual(
    speedTestPlan({ source: { type: "Site", id: "beta" }, customPrefix: "https://custom.test/" }, SITES),
    { targets: ["Beta (https://beta.test/gh)", "GitHub (github.com)"], githubOnly: false, blocked: null },
  );
  assert.deepEqual(
    speedTestPlan({ source: { type: "Site", id: "gone" }, customPrefix: "" }, SITES),
    { targets: [], githubOnly: false, blocked: "site" },
  );
  assert.deepEqual(
    speedTestPlan({ source: { type: "Custom" }, customPrefix: "https://custom.test/gh" }, SITES),
    {
      targets: ["Custom accelerator address (https://custom.test/gh)", "GitHub (github.com)"],
      githubOnly: false,
      blocked: null,
    },
  );
  assert.deepEqual(
    speedTestPlan({ source: { type: "Custom" }, customPrefix: "http://bad.test/" }, SITES),
    { targets: [], githubOnly: false, blocked: "custom" },
  );
});

test("metric formatting and failure localization avoid NaN and cover all failure kinds", () => {
  setLanguage("EnUs");
  assert.equal(formatTtfb(null), "—");
  assert.equal(formatTtfb(42), "42 ms");
  assert.equal(formatTtfb(1250), "1.25 s");
  assert.equal(formatSpeed(null), "—");
  assert.equal(formatSpeed(512), "512 B/s");
  assert.equal(formatSpeed(1024 * 1024), "1.0 MB/s");

  assert.equal(speedTestTargetSelectValue({ type: "Github" }), "GithubOnly");
  assert.equal(speedTestTargetSelectValue({ type: "Site", id: "alpha" }), "site:alpha");
  assert.equal(speedTestTargetSelectValue({ type: "Custom" }), "Custom");

  for (const language of LANGUAGES) {
    setLanguage(language);
    for (const failure of [
      { kind: "http", status: 502 },
      { kind: "unreachable" },
      { kind: "timedOut" },
      { kind: "interrupted" },
      { kind: "intercepted" },
      { kind: "tls" },
      { kind: "redirectRefused" },
      { kind: "unexpectedContent" },
      { kind: "invalidRange" },
      { kind: "invalidProxy" },
      { kind: "other" },
    ] as const) {
      const text = speedTestFailureText(failure);
      assert.ok(text.length > 0 && !text.includes("{"), `bad text for ${language} ${failure.kind}: ${text}`);
    }
  }
});

test("Custom speed-test row matches normalized tested destination and restores it on choice", () => {
  const customEntry: SpeedTestEntry = {
    target: { type: "Custom" },
    label: "Custom",
    destination: "https://custom-a.test/",
    status: "Done",
    ttfbMs: 25,
    bytesRead: 1024 * 1024,
    bytesPerSec: 2_000_000,
    failure: null,
  };
  const siteEntry: SpeedTestEntry = {
    ...customEntry,
    target: { type: "Site", id: "alpha" },
    label: "Alpha",
    destination: "https://alpha.test/",
  };
  const ghEntry: SpeedTestEntry = {
    ...customEntry,
    target: { type: "Github" },
    label: "GitHub",
    destination: "github.com",
  };

  assert.equal(speedTestEntryMatchesDraft(customEntry, { source: { type: "Custom" }, customPrefix: "https://custom-a.test/" }), true);
  assert.equal(speedTestEntryMatchesDraft(customEntry, { source: { type: "Custom" }, customPrefix: "https://custom-a.test" }), true);
  assert.equal(speedTestEntryMatchesDraft(customEntry, { source: { type: "Custom" }, customPrefix: "https://custom-b.test/" }), false);
  assert.equal(speedTestEntryMatchesDraft(customEntry, { source: { type: "Custom" }, customPrefix: "" }), false);
  assert.equal(speedTestEntryMatchesDraft(customEntry, { source: { type: "Auto" }, customPrefix: "https://custom-a.test/" }), false);
  assert.deepEqual(speedTestEntryChoice(customEntry), { sourceValue: "Custom", customPrefix: "https://custom-a.test/" });

  assert.equal(speedTestEntryMatchesDraft(siteEntry, { source: { type: "Site", id: "alpha" }, customPrefix: "" }), true);
  assert.equal(speedTestEntryMatchesDraft(siteEntry, { source: { type: "Site", id: "beta" }, customPrefix: "" }), false);
  assert.deepEqual(speedTestEntryChoice(siteEntry), { sourceValue: "site:alpha", customPrefix: null });

  assert.equal(speedTestEntryMatchesDraft(ghEntry, { source: { type: "GithubOnly" }, customPrefix: "" }), true);
  assert.equal(speedTestEntryMatchesDraft(ghEntry, { source: { type: "Auto" }, customPrefix: "" }), false);
  assert.deepEqual(speedTestEntryChoice(ghEntry), { sourceValue: "GithubOnly", customPrefix: null });
});
