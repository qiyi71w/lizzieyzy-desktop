// 落子声 (Utils.playVoiceFile): the program's three sounds, or the files the user imported in their
// place (综合设置 > 对局与操作 > 落子声), at the configured volume. An imported file the webview
// cannot play is marked unavailable and the program's own sound plays instead.
import { isApiError, stoneSoundFile } from "../contract/client";
import type { CustomStoneSound, StoneSound, StoneSoundSettings } from "../contract/generated";
import { claimPreview, stopPreview } from "./previewSlot";

export { claimPreview, stopPreview };

export const STONE_SOUNDS: readonly StoneSound[] = ["Stone", "DeadStone", "DeadStoneMore"];

/** Longest imported sound, in seconds. */
export const MAX_SECONDS = 3;

/** A file the webview reports this long is refused as too long without decoding it to the end: a
 *  low-bitrate file under the size limit can last an hour and decode to gigabytes. The wide margin
 *  covers a VBR MP3 whose reported length is only an estimate. */
const NO_DECODE_SECONDS = 30;

/** Java sound files per `Utils.playVoiceFile` (assets/sound). */
const BUILT_IN: Record<StoneSound, string> = {
  Stone: "/assets/sound/Stone.wav",
  DeadStone: "/assets/sound/deadStone.wav",
  DeadStoneMore: "/assets/sound/deadStoneMore.wav",
};

export function builtInSound(sound: StoneSound): string {
  return BUILT_IN[sound];
}

/** The imported file `settings` name for `sound`, if any. */
export function customSound(settings: StoneSoundSettings, sound: StoneSound): CustomStoneSound | null {
  return sound === "Stone" ? settings.stone : sound === "DeadStone" ? settings.deadStone : settings.deadStoneMore;
}

/** A file the webview can play: an object URL of its bytes (revoke it when done) and its length. */
export interface LoadedSound {
  url: string;
  seconds: number;
}

/** Why a file cannot be used. */
export type SoundFailure = "unreadable" | "unsupported" | "tooLarge" | "undecodable";

/** Reads the file at `path`, lets the webview load it as playback would and decodes it to the
 *  end, unless the webview already reports it far too long. */
export async function loadSound(path: string): Promise<LoadedSound | SoundFailure> {
  let bytes: ArrayBuffer;
  try {
    bytes = await stoneSoundFile(path);
  } catch (e) {
    const reason = isApiError(e) ? e.message : "";
    return reason === "stoneSoundTooLarge" ? "tooLarge" : reason === "stoneSoundUnsupported" ? "unsupported" : "unreadable";
  }
  const head = String.fromCharCode(...new Uint8Array(bytes, 0, Math.min(4, bytes.byteLength)));
  const url = URL.createObjectURL(new Blob([bytes], { type: head === "RIFF" ? "audio/wav" : "audio/mpeg" }));
  const seconds = await playableLength(url);
  if (seconds !== null && seconds > NO_DECODE_SECONDS) return { url, seconds };
  const decoded = seconds === null ? "failed" : await decodedLength(bytes);
  if (seconds === null || decoded === "failed") {
    URL.revokeObjectURL(url);
    return "undecodable";
  }
  return { url, seconds: decoded ?? seconds };
}

/** The length of `bytes` decoded to the end; null where the webview has no Web Audio decoder,
 *  "failed" when it cannot decode them all. */
async function decodedLength(bytes: ArrayBuffer): Promise<number | null | "failed"> {
  if (typeof OfflineAudioContext === "undefined") return null;
  try {
    return (await new OfflineAudioContext(1, 1, 44100).decodeAudioData(bytes.slice(0))).duration;
  } catch {
    return "failed";
  }
}

/** How long `url` plays once the webview can start it; null when it reports an error, its length
 *  is unknown, or it is not ready within 5 s. */
function playableLength(url: string): Promise<number | null> {
  const { promise, resolve } = Promise.withResolvers<number | null>();
  const audio = new Audio();
  audio.preload = "auto";
  const done = (seconds: number | null) => {
    clearTimeout(timer);
    audio.oncanplay = audio.onerror = null;
    audio.removeAttribute("src");
    audio.load();
    resolve(seconds);
  };
  const timer = setTimeout(() => done(null), 5000);
  audio.oncanplay = () => done(Number.isFinite(audio.duration) ? audio.duration : null);
  audio.onerror = () => done(null);
  audio.src = url;
  return promise;
}

/** The configured files, each loaded once its path changes. */
type Slot = { path: string; state: "loading" } | { path: string; state: "ready"; url: string } | { path: string; state: "unavailable" };
const slots = new Map<StoneSound, Slot>();
const listeners = new Set<() => void>();

/** What plays for `sound`: the program's own (`default`), an imported file still loading (the
 *  program's own plays meanwhile), the imported file, or the program's own because the imported
 *  file cannot be played. */
export type StoneSoundStatus = Slot["state"] | "default";

export function stoneSoundStatus(sound: StoneSound): StoneSoundStatus {
  return slots.get(sound)?.state ?? "default";
}

/** The object URL of the configured file for `sound` while it is ready. */
export function configuredSound(sound: StoneSound): string | null {
  const slot = slots.get(sound);
  return slot?.state === "ready" ? slot.url : null;
}

/** Calls `listener` whenever a status changes; returns what ends the subscription. */
export function onStoneSoundStatus(listener: () => void): () => void {
  listeners.add(listener);
  return () => void listeners.delete(listener);
}

function set(sound: StoneSound, slot: Slot | null): void {
  const previous = slots.get(sound);
  if (previous?.state === "ready" && (slot?.state !== "ready" || slot.url !== previous.url)) URL.revokeObjectURL(previous.url);
  if (slot) slots.set(sound, slot);
  else slots.delete(sound);
  for (const listener of listeners) listener();
}

/** Follows the committed settings: loads each configured file whose path changed, and each file
 *  a sound in `renewed` uses (its file was just chosen again, so its copy may have been written
 *  anew; other sounds sharing that copy load it again too). */
export function followStoneSounds(
  settings: StoneSoundSettings,
  renewed: ReadonlySet<StoneSound> = new Set(),
  renewedPaths: ReadonlySet<string> = new Set(),
): void {
  const rewritten = new Set([
    ...renewedPaths,
    ...[...renewed].map((sound) => customSound(settings, sound)?.path).filter((path): path is string => !!path),
  ]);
  for (const sound of STONE_SOUNDS) {
    const path = customSound(settings, sound)?.path ?? "";
    const slot = slots.get(sound);
    if ((slot?.path ?? "") === path && !rewritten.has(path)) continue;
    if (!path) {
      set(sound, null);
      continue;
    }
    const loading: Slot = { path, state: "loading" };
    set(sound, loading);
    void loadSound(path).then((loaded) => {
      if (slots.get(sound) !== loading) {
        if (typeof loaded !== "string") URL.revokeObjectURL(loaded.url);
        return;
      }
      set(sound, typeof loaded === "string" ? { path, state: "unavailable" } : { path, state: "ready", url: loaded.url });
    });
  }
}

let playing = 0;
let last: { sound: StoneSound; source: "default" | "custom"; volume: number } | null = null;

/** Like Java's `msemaphoretryroom`, at most two stone sounds overlap; a step while two are
 *  playing stays silent. Playback failures are ignored (sound is optional). */
export function playStoneSound(sound: StoneSound, volume: number): void {
  if (playing >= 2) return;
  const slot = slots.get(sound);
  const custom = slot?.state === "ready" ? slot : null;
  last = { sound, source: custom ? "custom" : "default", volume };
  if (!custom) {
    start(BUILT_IN[sound], volume);
    return;
  }
  start(custom.url, volume, () => {
    if (slots.get(sound) === custom) set(sound, { path: custom.path, state: "unavailable" });
    last = { sound, source: "default", volume };
    start(BUILT_IN[sound], volume);
  });
}

/** Starts `url`; returns what stops it. */
function start(url: string, volume: number, unplayable?: () => void): () => void {
  playing++;
  let ended = false;
  const done = () => {
    if (!ended) {
      ended = true;
      playing--;
    }
  };
  const audio = new Audio(url);
  audio.volume = Math.min(Math.max(volume, 0), 100) / 100;
  audio.addEventListener("ended", done, { once: true });
  audio.addEventListener(
    "error",
    () => {
      done();
      unplayable?.();
    },
    { once: true },
  );
  audio.play().catch(done);
  return () => {
    audio.pause();
    done();
  };
}

/** 试听: plays `url` once at `volume`, stopping the previous preview. It counts toward the two
 *  stone sounds that may overlap, so it stays silent while two play. */
export function previewSound(url: string, volume: number): void {
  stopPreview();
  if (playing >= 2) return;
  claimPreview(start(url, volume));
}

/** For acceptance automation: what each sound plays and the last sound started. */
export function stoneSoundReport(): { status: Record<StoneSound, StoneSoundStatus>; last: typeof last } {
  return {
    status: { Stone: stoneSoundStatus("Stone"), DeadStone: stoneSoundStatus("DeadStone"), DeadStoneMore: stoneSoundStatus("DeadStoneMore") },
    last,
  };
}
