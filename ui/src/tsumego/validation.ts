// Pure validation and feedback mapping for 死活围墙 (the 死活分析 bar and its tests). Keeps the
// wall distance field aligned with `lizzie_core::tsumego::max_wall_distance` and names the
// product message of each `TsumegoFrameFailure`.
import type { BoardSize, TsumegoFrameFailure } from "../contract/generated.ts";

export const MIN_WALL_DISTANCE = 1;
const INT32_MIN = -2147483648;
const INT32_MAX = 2147483647;

/** Exact mirror of `lizzie_core::tsumego::max_wall_distance`. */
export function maxWallDistance(size: BoardSize): number {
  return Math.max(size.width, size.height) - 3;
}

export type WallDistanceCheck =
  | { ok: true; value: number }
  | { ok: false; failure: Extract<TsumegoFrameFailure, { type: "InvalidWallDistance" }> };

/** Parses and validates a user-typed wall distance against `size`.
 *  Rejects empty strings, decimals, non-numeric input, values below 1, values above the board's
 *  maximum wall distance, and boards too small to fit any wall. Never falls back to an old value. */
export function validateWallDistance(raw: string, size: BoardSize): WallDistanceCheck {
  const min = MIN_WALL_DISTANCE;
  const max = maxWallDistance(size);
  if (max < min) {
    return { ok: false, failure: { type: "InvalidWallDistance", min, max } };
  }
  const trimmed = raw.trim();
  if (!/^[+-]?\d+$/.test(trimmed)) {
    return { ok: false, failure: { type: "InvalidWallDistance", min, max } };
  }
  const value = Number(trimmed);
  if (!Number.isSafeInteger(value) || value < INT32_MIN || value > INT32_MAX || value < min || value > max) {
    return { ok: false, failure: { type: "InvalidWallDistance", min, max } };
  }
  return { ok: true, value };
}

/** A registered product message key with its format arguments. */
export interface ProductMessage {
  key: string;
  args: (string | number)[];
}

/** Maps a `TsumegoFrameFailure` to a registered product message key and format arguments. */
export function frameFailureMessage(reason: TsumegoFrameFailure): ProductMessage {
  switch (reason.type) {
    case "EmptyBoard":
      return { key: "tsumegoEmptyProblem", args: [] };
    case "AllEdgesTouched":
      return { key: "tsumegoAllEdgesTouched", args: [] };
    case "InvalidWallDistance":
      if (reason.max < reason.min) {
        return { key: "tsumegoBoardTooSmall", args: [] };
      }
      return { key: "tsumegoWallDistanceRange", args: [reason.min, reason.max] };
  }
}
