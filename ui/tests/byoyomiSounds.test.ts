// 读秒声 batch file matching (byoyomiMatch.ts) and playback/fallback/preview behavior
// (byoyomiController.ts). Run with `npm test`.
import assert from "node:assert/strict";
import { test } from "node:test";
import type { ByoyomiSoundSettings, CustomStoneSound } from "../src/contract/generated.ts";
import { createByoyomiController } from "../src/sound/byoyomiController.ts";
import { matchByoyomiSecond, planByoyomiBatch } from "../src/sound/byoyomiMatch.ts";
import { stopPreview } from "../src/sound/previewSlot.ts";

function defaultSettings(overrides: Partial<ByoyomiSoundSettings> = {}): ByoyomiSoundSettings {
  const seconds: ByoyomiSoundSettings["seconds"] = [null, null, null, null, null, null, null, null, null, null];
  return { enabled: true, volume: 100, mode: "Unified", unified: null, seconds, ...overrides };
}

class FakeAudio {
  static instances: FakeAudio[] = [];
  src: string;
  volume = 1;
  played = false;
  paused = false;
  private listeners = new Map<string, (() => void)[]>();

  constructor(src = "") {
    this.src = src;
    FakeAudio.instances.push(this);
  }
  addEventListener(event: string, fn: () => void) {
    const list = this.listeners.get(event) ?? [];
    list.push(fn);
    this.listeners.set(event, list);
  }
  play() {
    this.played = true;
    return Promise.resolve();
  }
  pause() {
    this.paused = true;
  }
  trigger(event: string) {
    for (const fn of this.listeners.get(event) ?? []) fn();
  }
}

function withFakeAudio(fn: () => Promise<void> | void) {
  return async () => {
    const prev = (globalThis as { Audio?: unknown }).Audio;
    FakeAudio.instances = [];
    (globalThis as { Audio?: unknown }).Audio = FakeAudio;
    try {
      await fn();
    } finally {
      stopPreview();
      (globalThis as { Audio?: unknown }).Audio = prev;
    }
  };
}

test("matchByoyomiSecond matches sole or trailing 0-9 digit runs and rejects out-of-range or ambiguous names", () => {
  assert.equal(matchByoyomiSecond("0.wav"), 0);
  assert.equal(matchByoyomiSecond("9.mp3"), 9);
  assert.equal(matchByoyomiSecond("byoyomi_3.wav"), 3);
  assert.equal(matchByoyomiSecond("voice-08.mp3"), 8);
  assert.equal(matchByoyomiSecond("countdown_00.wav"), 0);
  assert.equal(matchByoyomiSecond("countdown_5_final.wav"), 5);
  assert.equal(matchByoyomiSecond("pack2_voice_07.wav"), 7);

  // Rejects 10, 12, missing digits, and multiple digit runs not ending in a digit.
  assert.equal(matchByoyomiSecond("10.wav"), null);
  assert.equal(matchByoyomiSecond("byoyomi_12.mp3"), null);
  assert.equal(matchByoyomiSecond("beep.wav"), null);
  assert.equal(matchByoyomiSecond("pack2_2026_beep.wav"), null);
});

test("planByoyomiBatch orders matches 9..0, flags conflicts without overwriting, and collects unmatched files", () => {
  const plan = planByoyomiBatch(
    [
      "/tmp/0.wav",
      "/tmp/voice_9.mp3",
      "/tmp/9.wav",
      "/tmp/10.wav",
      "/tmp/beep.wav",
      "/tmp/countdown_3.wav",
    ],
    (p) => p.slice(p.lastIndexOf("/") + 1),
  );
  assert.deepEqual(plan.matched, [
    { second: 3, path: "/tmp/countdown_3.wav", name: "countdown_3.wav" },
    { second: 0, path: "/tmp/0.wav", name: "0.wav" },
  ]);
  assert.deepEqual(plan.conflicts, [{ second: 9, names: ["voice_9.mp3", "9.wav"] }]);
  assert.deepEqual(plan.unmatched, ["10.wav", "beep.wav"]);
});

test(
  "playback uses a single channel (each new second stops the previous), respects volume and stops immediately when disabled",
  withFakeAudio(async () => {
    const revoked: string[] = [];
    const ctrl = createByoyomiController(async (path) => ({ url: `blob:${path}`, seconds: 1.2 }), (u) => revoked.push(u));
    const unifiedFile: CustomStoneSound = { path: "/sounds/tick.wav", name: "tick.wav" };
    const settings = defaultSettings({ volume: 60, mode: "Unified", unified: unifiedFile });
    ctrl.follow(settings);
    await Promise.resolve();

    ctrl.play(9, settings);
    assert.equal(FakeAudio.instances.length, 1);
    assert.equal(FakeAudio.instances[0].src, "blob:/sounds/tick.wav");
    assert.equal(FakeAudio.instances[0].volume, 0.6);
    assert.equal(FakeAudio.instances[0].paused, false);
    assert.deepEqual(ctrl.report().last, { second: 9, mode: "Unified", source: "custom", volume: 60 });

    // Next second interrupts the previous sound on the single channel.
    ctrl.play(8, settings);
    assert.equal(FakeAudio.instances[0].paused, true);
    assert.equal(FakeAudio.instances.length, 2);
    assert.equal(FakeAudio.instances[1].paused, false);

    // Turning enabled off immediately stops the active sound and blocks further plays.
    const disabled = { ...settings, enabled: false };
    ctrl.follow(disabled);
    assert.equal(FakeAudio.instances[1].paused, true);
    ctrl.play(7, disabled);
    assert.equal(FakeAudio.instances.length, 2);

    // Clearing the slot revokes the old object URL.
    ctrl.follow(defaultSettings({ enabled: false, unified: null }));
    assert.deepEqual(revoked, ["blob:/sounds/tick.wav"]);
  }),
);

test(
  "PerSecond mode falls back directly to built-in n.wav (not unified) when unset or unplayable",
  withFakeAudio(async () => {
    const ctrl = createByoyomiController(async (path) => ({ url: `blob:${path}`, seconds: 0.8 }), () => undefined);
    const seconds = defaultSettings().seconds;
    seconds[9] = { path: "/sounds/nine.wav", name: "nine.wav" };
    const settings = defaultSettings({
      volume: 80,
      mode: "PerSecond",
      unified: { path: "/sounds/unified.wav", name: "unified.wav" },
      seconds,
    });
    ctrl.follow(settings);
    await Promise.resolve();

    // Unset second 5 plays built-in 5.wav, not unified.wav.
    ctrl.play(5, settings);
    assert.equal(FakeAudio.instances[0].src, "/assets/sound/5.wav");
    assert.equal(ctrl.report().last?.source, "default");

    // Set second 9 plays custom, and if playback errors it marks unavailable and falls back to 9.wav.
    ctrl.play(9, settings);
    assert.equal(FakeAudio.instances[1].src, "blob:/sounds/nine.wav");
    FakeAudio.instances[1].trigger("error");
    assert.equal(ctrl.status(9), "unavailable");
    assert.equal(FakeAudio.instances[2].src, "/assets/sound/9.wav");
    assert.equal(ctrl.report().last?.source, "default");
  }),
);

test(
  "default unified preview plays 2.wav -> 1.wav -> 0.wav and cancels cleanly on stopPreview",
  withFakeAudio(async () => {
    const ctrl = createByoyomiController(async () => "unreadable", () => undefined);
    ctrl.previewDefault(50, 15);
    assert.equal(FakeAudio.instances.length, 1);
    assert.equal(FakeAudio.instances[0].src, "/assets/sound/2.wav");
    assert.equal(FakeAudio.instances[0].volume, 0.5);

    await new Promise((r) => setTimeout(r, 45));
    assert.equal(FakeAudio.instances.length, 3);
    assert.deepEqual(
      FakeAudio.instances.map((a) => a.src),
      ["/assets/sound/2.wav", "/assets/sound/1.wav", "/assets/sound/0.wav"],
    );
    assert.equal(FakeAudio.instances[0].paused, true);
    assert.equal(FakeAudio.instances[1].paused, true);

    // Cancelling before step 2 prevents later steps from firing.
    FakeAudio.instances = [];
    ctrl.previewDefault(70, 30);
    assert.equal(FakeAudio.instances.length, 1);
    stopPreview();
    assert.equal(FakeAudio.instances[0].paused, true);
    await new Promise((r) => setTimeout(r, 70));
    assert.equal(FakeAudio.instances.length, 1);
  }),
);
