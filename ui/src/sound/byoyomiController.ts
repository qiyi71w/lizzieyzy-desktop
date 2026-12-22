// Pure 读秒声 controller (no Tauri dependency): slot loading/status, single-channel countdown
// playback (each new second stops any earlier one), error fallback to built-in tones, and
// 3-tone default preview. `byoyomiSounds.ts` wires it to the app's `loadSound`.
import type { ByoyomiSoundMode, ByoyomiSoundSettings, CustomStoneSound } from "../contract/generated.ts";
import { BYOYOMI_SECONDS, type ByoyomiSecond } from "./byoyomiMatch.ts";
import { claimPreview } from "./previewSlot.ts";

export type ByoyomiSlotKey = "unified" | ByoyomiSecond;
export type ByoyomiSlotStatus = "default" | "loading" | "ready" | "unavailable";

export const BYOYOMI_SLOT_KEYS: readonly ByoyomiSlotKey[] = ["unified", ...BYOYOMI_SECONDS];

/** Default preview sequence for 统一读秒声: the final three descending tones, spaced 0.5 s apart. */
const DEFAULT_PREVIEW_SECONDS: readonly ByoyomiSecond[] = [2, 1, 0];
const DEFAULT_PREVIEW_STEP_MS = 500;

export function builtInByoyomiSound(second: ByoyomiSecond): string {
  return `/assets/sound/${second}.wav`;
}

export function byoyomiSlotFile(settings: ByoyomiSoundSettings, key: ByoyomiSlotKey): CustomStoneSound | null {
  return key === "unified" ? settings.unified : (settings.seconds[key] ?? null);
}

type Slot =
  | { path: string; state: "loading" }
  | { path: string; state: "ready"; url: string }
  | { path: string; state: "unavailable" };

export type ByoyomiLoadResult = { url: string; seconds: number } | string;
export type ByoyomiLoader = (path: string) => Promise<ByoyomiLoadResult>;

function normalizedVolume(volume: number): number {
  return Math.min(Math.max(volume, 0), 100) / 100;
}

function startAudio(url: string, volume: number, unplayable?: () => void): () => void {
  const audio = new Audio(url);
  audio.volume = normalizedVolume(volume);
  let stopped = false;
  audio.addEventListener(
    "error",
    () => {
      if (!stopped) unplayable?.();
    },
    { once: true },
  );
  audio.play().catch(() => undefined);
  return () => {
    stopped = true;
    audio.pause();
  };
}

export function createByoyomiController(loader: ByoyomiLoader, revokeUrl: (url: string) => void = (u) => URL.revokeObjectURL(u)) {
  const slots = new Map<ByoyomiSlotKey, Slot>();
  const listeners = new Set<() => void>();
  let stopActive: (() => void) | null = null;
  let playToken = 0;
  let requests = 0;
  let last: { second: ByoyomiSecond; mode: ByoyomiSoundMode; source: "default" | "custom"; volume: number } | null = null;

  const setSlot = (key: ByoyomiSlotKey, slot: Slot | null): void => {
    const previous = slots.get(key);
    if (previous?.state === "ready" && (slot?.state !== "ready" || slot.url !== previous.url)) {
      revokeUrl(previous.url);
    }
    if (slot) slots.set(key, slot);
    else slots.delete(key);
    for (const listener of listeners) listener();
  };

  const stop = (): void => {
    playToken++;
    const fn = stopActive;
    stopActive = null;
    fn?.();
  };

  const status = (key: ByoyomiSlotKey): ByoyomiSlotStatus => slots.get(key)?.state ?? "default";

  const configured = (key: ByoyomiSlotKey): string | null => {
    const slot = slots.get(key);
    return slot?.state === "ready" ? slot.url : null;
  };

  const onStatus = (listener: () => void): (() => void) => {
    listeners.add(listener);
    return () => void listeners.delete(listener);
  };

  const follow = (
    settings: ByoyomiSoundSettings,
    renewed: ReadonlySet<ByoyomiSlotKey> = new Set(),
    renewedPaths: ReadonlySet<string> = new Set(),
  ): void => {
    if (!settings.enabled) stop();
    const rewritten = new Set([
      ...renewedPaths,
      ...[...renewed].map((key) => byoyomiSlotFile(settings, key)?.path).filter((path): path is string => !!path),
    ]);
    for (const key of BYOYOMI_SLOT_KEYS) {
      const path = byoyomiSlotFile(settings, key)?.path ?? "";
      const slot = slots.get(key);
      if ((slot?.path ?? "") === path && !rewritten.has(path)) continue;
      if (!path) {
        setSlot(key, null);
        continue;
      }
      const loading: Slot = { path, state: "loading" };
      setSlot(key, loading);
      void loader(path).then((loaded) => {
        if (slots.get(key) !== loading) {
          if (typeof loaded !== "string") revokeUrl(loaded.url);
          return;
        }
        setSlot(
          key,
          typeof loaded === "string"
            ? { path, state: "unavailable" }
            : { path, state: "ready", url: loaded.url },
        );
      });
    }
  };

  const play = (second: number, settings: ByoyomiSoundSettings): void => {
    if (!settings.enabled || !Number.isInteger(second) || second < 0 || second > 9) return;
    const sec = second as ByoyomiSecond;
    stop();
    const mine = ++playToken;
    requests++;
    const key: ByoyomiSlotKey = settings.mode === "Unified" ? "unified" : sec;
    const slot = slots.get(key);
    const custom = slot?.state === "ready" ? slot : null;
    last = { second: sec, mode: settings.mode, source: custom ? "custom" : "default", volume: settings.volume };
    if (!custom) {
      stopActive = startAudio(builtInByoyomiSound(sec), settings.volume);
      return;
    }
    stopActive = startAudio(custom.url, settings.volume, () => {
      if (slots.get(key) === custom) setSlot(key, { path: custom.path, state: "unavailable" });
      if (playToken !== mine) return;
      last = { second: sec, mode: settings.mode, source: "default", volume: settings.volume };
      stopActive = startAudio(builtInByoyomiSound(sec), settings.volume);
    });
  };

  const previewSingle = (url: string, volume: number): void => {
    claimPreview(startAudio(url, volume));
  };

  const previewDefault = (volume: number, stepMs = DEFAULT_PREVIEW_STEP_MS): void => {
    let cancelled = false;
    let stopCurrent: (() => void) | null = null;
    const timers: ReturnType<typeof setTimeout>[] = [];
    const cancel = () => {
      cancelled = true;
      for (const timer of timers) clearTimeout(timer);
      timers.length = 0;
      stopCurrent?.();
      stopCurrent = null;
    };
    claimPreview(cancel);
    DEFAULT_PREVIEW_SECONDS.forEach((sec, index) => {
      const playStep = () => {
        if (cancelled) return;
        stopCurrent?.();
        stopCurrent = startAudio(builtInByoyomiSound(sec), volume);
      };
      if (index === 0) playStep();
      else timers.push(setTimeout(playStep, index * stepMs));
    });
  };

  const report = () => {
    const seconds = {} as Record<ByoyomiSecond, ByoyomiSlotStatus>;
    for (const sec of BYOYOMI_SECONDS) seconds[sec] = status(sec);
    return { unified: status("unified"), seconds, requests, last };
  };

  return { status, configured, onStatus, follow, play, stop, previewSingle, previewDefault, report };
}
