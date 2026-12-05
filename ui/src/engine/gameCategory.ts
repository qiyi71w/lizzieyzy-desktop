// Which engines may play a game on a record (人机对弈, 引擎对战): those of the 引擎类别 the record
// needs (GLOSSARY.md 引擎类别). An entry not identified yet is a Go engine, as the core speaks to
// it. Without the DOM.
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
