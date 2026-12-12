// What the 死活分析 bar and the board show of the session projection (`WorkbenchView.tsumego`):
// pure functions of the core's view, so the bar, the board painter and the tests read one meaning.
import type { Point, Stone, TsumegoEnterOutcome, TsumegoSessionView } from "../contract/generated.ts";
import { frameFailureMessage, type ProductMessage } from "./validation.ts";

/** The 死活围墙 drawn translucently over 原题面 in 编题态: the stones the frame would add (wall,
 *  territory and ko threats), row-major like the position, and which of them are ko threats. */
export interface FrameGhost {
  stones: (Stone | null)[];
  koThreats: Point[];
}

/** The frame preview to draw: only in 编题态, with 围墙预览 on and a frame that can be built. */
export function frameGhost(session: TsumegoSessionView | null, shown: boolean): FrameGhost | null {
  const preview = session?.phase === "Editing" ? session.preview : null;
  if (!shown || preview?.status !== "Ready") return null;
  return { stones: preview.ghost_stones, koThreats: preview.ko_threat_points };
}

const noRoom = (sides: Stone[]): ProductMessage[] =>
  sides.map((side) => ({ key: side === "Black" ? "tsumegoNoRoomBlack" : "tsumegoNoRoomWhite", args: [] }));

/** The bar's non-blocking notes for the session as it stands: why no frame can be built from
 *  原题面 (an empty problem, all four edges reached, a wall distance out of range), or a ko threat
 *  side the frame found no room for. Empty when the frame builds as asked. */
export function sessionNotes(session: TsumegoSessionView): ProductMessage[] {
  if (session.phase === "Analyzing") return noRoom(session.applied?.no_room ?? []);
  const preview = session.preview;
  switch (preview?.status) {
    case "Ready":
      return noRoom(preview.no_room);
    case "EmptyBoard":
      return [frameFailureMessage({ type: "EmptyBoard" })];
    case "AllEdgesTouched":
      return [frameFailureMessage({ type: "AllEdgesTouched" })];
    case "InvalidWallDistance":
      return [frameFailureMessage({ type: "InvalidWallDistance", min: preview.min, max: preview.max })];
    default:
      return [];
  }
}

/** The attacker 自动检测 resolved to, for the 自动（黑攻） badge; null with a chosen attacker or
 *  while no frame is resolved. */
export function autoAttacker(session: TsumegoSessionView): Stone | null {
  if (session.frame.attacker !== "Auto") return null;
  if (session.phase === "Analyzing") return session.applied?.attacker ?? null;
  const preview = session.preview;
  return preview?.status === "Ready" || preview?.status === "AllEdgesTouched" ? preview.attacker : null;
}

/** The 围墙贴目 of the frame in use (分析态) or about to be built (编题态); null without a frame. */
export function frameKomi(session: TsumegoSessionView): number | null {
  if (session.phase === "Analyzing") return session.applied?.komi ?? null;
  return session.preview?.status === "Ready" ? session.preview.komi : null;
}

/** What 死活题 (Shift+E, the menu, the toolbar button) says instead of entering 死活分析; null when
 *  the outcome entered 编题态. */
export function enterRefusal(outcome: TsumegoEnterOutcome): ProductMessage | null {
  switch (outcome.kind) {
    case "AllEdgesTouched":
      return { key: "tsumegoEnterAllEdges", args: [] };
    case "BoardTooSmall":
      return frameFailureMessage({ type: "InvalidWallDistance", min: outcome.min, max: outcome.max });
    case "EditingEmpty":
    case "EditingLocal":
      return null;
  }
}
