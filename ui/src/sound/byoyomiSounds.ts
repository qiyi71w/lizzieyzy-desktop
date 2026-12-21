// 读秒声 singleton wired to the app's `loadSound` transport.
import {
  builtInByoyomiSound,
  BYOYOMI_SLOT_KEYS,
  byoyomiSlotFile,
  createByoyomiController,
  type ByoyomiSlotKey,
} from "./byoyomiController";
import { loadSound } from "./stoneSounds";

export { builtInByoyomiSound, BYOYOMI_SLOT_KEYS, byoyomiSlotFile, type ByoyomiSlotKey };

const controller = createByoyomiController(loadSound);

export const byoyomiSoundStatus = controller.status;
export const configuredByoyomiSound = controller.configured;
export const onByoyomiSoundStatus = controller.onStatus;
export const followByoyomiSounds = controller.follow;
export const playByoyomiSound = controller.play;
export const stopByoyomiSound = controller.stop;
export const previewByoyomiSingle = controller.previewSingle;
export const previewByoyomiDefault = controller.previewDefault;
export const byoyomiSoundReport = controller.report;
