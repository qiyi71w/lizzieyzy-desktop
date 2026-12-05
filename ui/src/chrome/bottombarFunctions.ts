// The bottom bar's buttons by name with the function each performs (a menu or function search id),
// which the 功能可用性表 judges the button and its 更多 item (`bottombar.more.<name>`) by. null: a
// button whose action is no such function: 批量分析 and 同步 open popups whose items are judged
// by their own ids, and 落子评价 / 手数 cycle a display choice of their own. bottombar.ts names its
// buttons by this map's keys, so every button has its entry.
import { unavailableReason, type UnavailableReason } from "../availability/table.ts";
import type { GameType } from "../contract/generated.ts";

export const BOTTOM_BAR_FUNCTIONS = {
  analyse: "analysis.toggle",
  batchOpen: null,
  openfile: "files.open",
  savefile: "files.save",
  remoteComputeButton: "engine.remote",
  downloadWeightButton: "weights.download",
  kataEstimate: "menu.kataEstimate",
  heatMap: "menu.showHeatmap",
  analyzeList: "menu.SuggestionList",
  badMoves: "analysis.bad-moves",
  refresh: "board.refresh",
  liveButton: null,
  firstButton: "menu.jumpToFirst",
  backward10: "review.previous-ten",
  backward1: "review.previous",
  txtMoveNumber: "review.goto",
  gotomove: "review.goto",
  forward1: "review.next",
  forward10: "review.next-ten",
  lastButton: "menu.jumpToLast",
  autoPlay: "menu.makeAutoPlay",
  tryPlay: "board.try-play",
  backMain: "menu.backToMainBranch",
  setMain: "menu.setAsMain",
  moveRank: null,
  move: null,
  coords: "menu.coordsMenu",
  finalScore: "menu.scoreGame",
  clearButton: "files.new",
  deleteMove: "board.delete-without-prompt",
} as const satisfies Record<string, string | null>;

export type BottomBarName = keyof typeof BOTTOM_BAR_FUNCTIONS;

/** The function id of button `name`'s item in 更多. */
export const moreId = (name: string): string => `bottombar.more.${name}`;

/** Why button `name` and its 更多 item cannot be used on a record of `gameType`, or null. */
export function bottomBarReason(name: BottomBarName, gameType: GameType | undefined): UnavailableReason | null {
  const id = BOTTOM_BAR_FUNCTIONS[name];
  return id === null ? null : unavailableReason(id, gameType);
}
