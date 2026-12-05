// What the new-record entries make and the numbers of the Gomoku controls, without the DOM:
// 文件 > 新建's list (shared by the toolbar's 新建 arrow), the Gomoku sizes a new record takes and
// how a 和棋归属 value leans (GLOSSARY.md 和棋归属).
import type { EditCommand, EditTarget, GameType, GomokuRule } from "../contract/generated";

/** The sizes a new Gomoku record takes (a record read from a file keeps whatever size it has). */
export const GOMOKU_SIZE = { min: 15, max: 20 } as const;

/** 和棋归属's range. */
export const DRAW_BIAS = { min: -10, max: 10 } as const;

/** One kind of new record: its menu id, its text's product key, and the record it makes. */
export interface NewRecordItem {
  id: string;
  key: string;
  gameType: GameType;
  rule: GomokuRule;
}

/** 文件 > 新建's kinds, in the menu's order: a Go record, then a Gomoku record of each rule. Each
 *  makes its game type's default size (Go 19, Gomoku 15); 其他棋盘大小… follows them. */
export const NEW_RECORD_ITEMS: readonly NewRecordItem[] = [
  { id: "files.new-go", key: "newGoRecord", gameType: "Go", rule: "Freestyle" },
  { id: "files.new-gomoku-renju", key: "newGomokuRenju", gameType: "Gomoku", rule: "Renju" },
  { id: "files.new-gomoku-freestyle", key: "newGomokuFreestyle", gameType: "Gomoku", rule: "Freestyle" },
  { id: "files.new-gomoku-standard", key: "newGomokuStandard", gameType: "Gomoku", rule: "Standard" },
  { id: "files.new-gomoku-caro", key: "newGomokuCaro", gameType: "Gomoku", rule: "Caro" },
];

/** The 五子棋规则 panel's and the board size dialog's order of the rules. */
export const GOMOKU_RULES: readonly GomokuRule[] = ["Freestyle", "Standard", "Renju", "Caro"];

/** The command that makes `item`'s record, at its game type's default size. */
export function newRecordCommand(item: NewRecordItem, confirmed: EditTarget | null): EditCommand {
  return { op: "NewRecord", game_type: item.gameType, gomoku_rule: item.rule, size: null, confirmed };
}

/** Whether a new Gomoku record can have `lines` lines each way. */
export function gomokuSizeOk(lines: number): boolean {
  return Number.isInteger(lines) && lines >= GOMOKU_SIZE.min && lines <= GOMOKU_SIZE.max;
}

/** Whom a 和棋归属 value counts a draw for, and that side's share of a draw: none at 0 (each
 *  half), White 50+5n % above it, Black 50−5n % below it. */
export function drawLean(bias: number): { side: "Black" | "White"; percent: number } | null {
  if (bias === 0) return null;
  return bias > 0 ? { side: "White", percent: 50 + 5 * bias } : { side: "Black", percent: 50 - 5 * bias };
}
