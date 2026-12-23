// 引擎类别 (GLOSSARY.md) without the DOM: which engines may play a game on a record (人机对弈,
// 引擎对战), those of the category the record needs; and what the engine list's 棋类 choice and its
// groups' order come to. An entry not identified yet is a Go engine, as the core speaks to it.
import type { CategoryChoice, EngineCategory, GameType, GomokuRule } from "../contract/generated";

/** The category a record needs: Go for a Go record, Caro for a Caro record, else Gomoku. */
export function recordCategory(gameType: GameType, rule: GomokuRule): EngineCategory {
  if (gameType === "Go") return "Go";
  return rule === "Caro" ? "Caro" : "Gomoku";
}

/** Whether an engine entry can play a game on a record that needs `required`. */
export function canPlay(entry: { category?: CategoryChoice }, required: EngineCategory): boolean {
  return (entry.category?.category ?? "Go") === required;
}

/** The entry a game's engine box starts on: `preferred` when it can play, else the first one that
 *  can, else -1. */
export function firstPlayable(entries: readonly { category?: CategoryChoice }[], required: EngineCategory, preferred: number): number {
  if (entries[preferred] && canPlay(entries[preferred], required)) return preferred;
  return entries.findIndex((e) => canPlay(e, required));
}

/** The 棋类 choice of an entry: 自动识别 (its engine's report, or a 智子 weight, decides) or the
 *  category the user chose. */
export type CategoryMode = "Auto" | EngineCategory;

export function categoryMode(choice: CategoryChoice | undefined): CategoryMode {
  return choice?.source === "User" ? choice.category : "Auto";
}

/** The category an entry saved with `saved` has under the choice `mode`: 自动识别 keeps what was
 *  reported, and leaves an entry the user had chosen for to be identified again. */
export function chosenCategory(mode: CategoryMode, saved: CategoryChoice | undefined): CategoryChoice | undefined {
  if (mode === categoryMode(saved)) return saved;
  return mode === "Auto" ? undefined : { category: mode, source: "User" };
}

const DEFAULT_BOARD: Record<EngineCategory, number> = { Go: 19, Gomoku: 15, Caro: 15 };

/** The board size an entry of `from` takes when it becomes one of `to`, as the core's
 *  `EngineProfile::set_category`: the default size follows the category, another one stays. */
export function boardFor(size: [width: number, height: number], from: EngineCategory, to: EngineCategory): [width: number, height: number] {
  return size.every((side) => side === DEFAULT_BOARD[from]) ? [DEFAULT_BOARD[to], DEFAULT_BOARD[to]] : size;
}

/** `order` with the group `kind` at place `to` among the groups in `shown` (those with entries, in
 *  the list's order); a group without entries keeps its place. */
export function movedGroup(order: readonly EngineCategory[], shown: readonly EngineCategory[], kind: EngineCategory, to: number): EngineCategory[] {
  const next = shown.filter((other) => other !== kind);
  next.splice(to, 0, kind);
  return order.map((other) => shown.includes(other) ? next.shift()! : other);
}
