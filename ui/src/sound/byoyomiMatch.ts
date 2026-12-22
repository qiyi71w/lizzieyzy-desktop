// 读秒声 batch file matching: maps chosen file names to the ten countdown seconds (9 down to 0).

/** Countdown seconds in the order they play (`9.wav` down to `0.wav`). */
export const BYOYOMI_SECONDS = [9, 8, 7, 6, 5, 4, 3, 2, 1, 0] as const;

export type ByoyomiSecond = (typeof BYOYOMI_SECONDS)[number];

/** Matches `fileName` (without directory) to a countdown second `0`–`9`, or null when the name has
 *  no unambiguous single digit in `0`–`9`.
 *  Rules:
 *  - Strip the last file extension (`.wav`, `.mp3`, etc.).
 *  - Collect all contiguous ASCII digit runs in the stem.
 *  - Use the sole run when there is only one, or the trailing run when the stem ends with digits.
 *  - Parse after stripping leading zeroes; accept only values `0`–`9` (`10`, `12`, etc. are null). */
export function matchByoyomiSecond(fileName: string): ByoyomiSecond | null {
  const dot = fileName.lastIndexOf(".");
  const stem = dot > 0 ? fileName.slice(0, dot) : fileName;
  const runs = stem.match(/\d+/g);
  if (!runs || runs.length === 0) return null;
  let digits: string;
  if (runs.length === 1) {
    digits = runs[0];
  } else {
    const trailing = /(\d+)$/.exec(stem);
    if (!trailing) return null;
    digits = trailing[1];
  }
  const value = Number(digits);
  if (!Number.isInteger(value) || value < 0 || value > 9) return null;
  return value as ByoyomiSecond;
}

export interface BatchMatchedFile {
  second: ByoyomiSecond;
  path: string;
  name: string;
}

export interface BatchConflict {
  second: ByoyomiSecond;
  names: string[];
}

export interface BatchMatchPlan {
  /** Unambiguous matches ordered from 9 down to 0. */
  matched: BatchMatchedFile[];
  /** File names whose stem did not map to a single second `0`–`9`. */
  unmatched: string[];
  /** Seconds matched by two or more files in the same selection; none of them overwrite the slot. */
  conflicts: BatchConflict[];
}

/** Classifies `paths` for a single 批量选择文件… pick into unambiguous matches, unmatched names,
 *  and per-second conflicts. */
export function planByoyomiBatch(paths: readonly string[], fileNameOf: (path: string) => string): BatchMatchPlan {
  const bySecond = new Map<ByoyomiSecond, { path: string; name: string }[]>();
  const unmatched: string[] = [];
  for (const path of paths) {
    const name = fileNameOf(path);
    const second = matchByoyomiSecond(name);
    if (second === null) {
      unmatched.push(name);
      continue;
    }
    const bucket = bySecond.get(second) ?? [];
    bucket.push({ path, name });
    bySecond.set(second, bucket);
  }
  const matched: BatchMatchedFile[] = [];
  const conflicts: BatchConflict[] = [];
  for (const second of BYOYOMI_SECONDS) {
    const bucket = bySecond.get(second);
    if (!bucket) continue;
    if (bucket.length === 1) matched.push({ second, path: bucket[0].path, name: bucket[0].name });
    else conflicts.push({ second, names: bucket.map((entry) => entry.name) });
  }
  return { matched, unmatched, conflicts };
}
