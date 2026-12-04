// 终局点目's result line (ScoreResult.setScore) in Java's words for the core's verdict.
import type { ScoreVerdict } from "../contract/generated";
import { t } from "../i18n/index.ts";

/** CountVerdict's words: a draw, a draw won by whoever passed first, or the winner, the margin and
 *  the unit, which Java writes one after the other (ScoreResult.blackWin + margin + points). */
export function scoreResultText(v: ScoreVerdict): string {
  if (v.type === "Draw") return t("ScoreResult.draw");
  if (v.type === "DrawToFirstPasser") return v.winner === "Black" ? t("ScoreResult.blackWinsDraw") : t("ScoreResult.whiteWinsDraw");
  return `${v.winner === "Black" ? t("ScoreResult.blackWin") : t("ScoreResult.whiteWin")}${v.margin}${t("ScoreResult.points")}`;
}
