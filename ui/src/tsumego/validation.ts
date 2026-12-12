// Pure validation and feedback mapping for 死活围墙 (shared by the transitional dialog and tests).
// Keeps front-end validation aligned with `lizzie_core::tsumego::max_wall_distance` and
// `CommandResult::TsumegoNotFramed` / `TsumegoFramed`.
import type { BoardSize, CommandResult, Stone, TsumegoFrameFailure } from "../contract/generated.ts";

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

export type TsumegoFeedback =
  | { kind: "framed"; attacker: Stone; komi: number; noRoom: Stone[] }
  | { kind: "notFramed"; key: string; args: (string | number)[] }
  | { kind: "ignored" };

/** Maps a `TsumegoFrameFailure` to a registered product message key and format arguments. */
export function frameFailureMessage(reason: TsumegoFrameFailure): { key: string; args: (string | number)[] } {
  switch (reason.type) {
    case "EmptyBoard":
      return { key: "tsumegoEmptyBoard", args: [] };
    case "AllEdgesTouched":
      return { key: "tsumegoAllEdgesTouched", args: [] };
    case "InvalidWallDistance":
      if (reason.max < reason.min) {
        return { key: "tsumegoBoardTooSmall", args: [] };
      }
      return { key: "tsumegoWallDistanceRange", args: [reason.min, reason.max] };
  }
}

/** Classifies a `FrameTsumego` command result for the transitional UI entry. */
export function classifyFrameResult(result: CommandResult | null | undefined): TsumegoFeedback {
  if (!result) return { kind: "ignored" };
  if (result.type === "TsumegoFramed") {
    return { kind: "framed", attacker: result.attacker, komi: result.komi, noRoom: result.no_room };
  }
  if (result.type === "TsumegoNotFramed") {
    const msg = frameFailureMessage(result.reason);
    return { kind: "notFramed", key: msg.key, args: msg.args };
  }
  return { kind: "ignored" };
}
