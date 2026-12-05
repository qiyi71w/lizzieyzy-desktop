// How a Gomoku game ends, in a game against the engine and in an engine match (spec 胜负与终局):
// five in a row wins, a full board or both sides passing in a row is a draw, and the engine
// choosing a 禁手点 for Black stops the game without a result.
import type { DrawReason, ForbiddenMoveView, Stone } from "../contract/generated";
import { product, registerProduct } from "../i18n";
import { frameCoordinate } from "../workbench/paint";
import { state } from "../app";

registerProduct({
  ZhCn: {
    gomokuTheEngine: "引擎",
    gomokuFiveBlack: "黑方连成五子，黑胜。",
    gomokuFiveWhite: "白方连成五子，白胜。",
    gomokuDraw: "棋盘已下满，和棋。",
    gomokuDrawShort: "和棋（棋盘已下满）",
    gomokuPassDraw: "双方连续停一手，和棋。",
    gomokuPassDrawShort: "和棋（双方连续停一手）",
    gomokuKindDoubleThree: "三三",
    gomokuKindDoubleFour: "四四",
    gomokuKindOverline: "长连",
    gomokuForbiddenStop: "第 {0} 手：{1}要下在 {2}，这是黑方禁手（{3}），{4}规则不允许。对局已停止，不记胜负。",
  },
  ZhTw: {
    gomokuTheEngine: "引擎",
    gomokuFiveBlack: "黑方連成五子，黑勝。",
    gomokuFiveWhite: "白方連成五子，白勝。",
    gomokuDraw: "棋盤已下滿，和棋。",
    gomokuDrawShort: "和棋（棋盤已下滿）",
    gomokuPassDraw: "雙方連續停一手，和棋。",
    gomokuPassDrawShort: "和棋（雙方連續停一手）",
    gomokuKindDoubleThree: "三三",
    gomokuKindDoubleFour: "四四",
    gomokuKindOverline: "長連",
    gomokuForbiddenStop: "第 {0} 手：{1}要下在 {2}，這是黑方禁手（{3}），{4}規則不允許。對局已停止，不記勝負。",
  },
  EnUs: {
    gomokuTheEngine: "the engine",
    gomokuFiveBlack: "Black made five in a row. Black wins.",
    gomokuFiveWhite: "White made five in a row. White wins.",
    gomokuDraw: "The board is full. The game is a draw.",
    gomokuDrawShort: "draw (the board is full)",
    gomokuPassDraw: "Both sides passed in a row. The game is a draw.",
    gomokuPassDrawShort: "draw (both sides passed in a row)",
    gomokuKindDoubleThree: "double three",
    gomokuKindDoubleFour: "double four",
    gomokuKindOverline: "overline",
    gomokuForbiddenStop: "Move {0}: {1} chose {2}, a forbidden move for Black ({3}) that {4} does not allow. The game has stopped without a result.",
  },
  JaJp: {
    gomokuTheEngine: "エンジン",
    gomokuFiveBlack: "黒が五連を作りました。黒の勝ちです。",
    gomokuFiveWhite: "白が五連を作りました。白の勝ちです。",
    gomokuDraw: "盤面が埋まりました。引き分けです。",
    gomokuDrawShort: "引き分け（盤面が埋まりました）",
    gomokuPassDraw: "両者が続けてパスしました。引き分けです。",
    gomokuPassDrawShort: "引き分け（両者が続けてパス）",
    gomokuKindDoubleThree: "三三",
    gomokuKindDoubleFour: "四四",
    gomokuKindOverline: "長連",
    gomokuForbiddenStop: "第 {0} 手：{1} が {2} に打とうとしました。黒の禁手（{3}）で、{4}では打てません。対局を止めました。勝敗は記録しません。",
  },
  KoKr: {
    gomokuTheEngine: "엔진",
    gomokuFiveBlack: "흑이 오목을 만들었습니다. 흑 승입니다.",
    gomokuFiveWhite: "백이 오목을 만들었습니다. 백 승입니다.",
    gomokuDraw: "판이 가득 찼습니다. 무승부입니다.",
    gomokuDrawShort: "무승부(판이 가득 참)",
    gomokuPassDraw: "양쪽이 연달아 패스했습니다. 무승부입니다.",
    gomokuPassDrawShort: "무승부(양쪽이 연달아 패스)",
    gomokuKindDoubleThree: "삼삼",
    gomokuKindDoubleFour: "사사",
    gomokuKindOverline: "장목",
    gomokuForbiddenStop: "{0}수: {1}이(가) {2}에 두려고 했습니다. 흑의 금수({3})라 {4} 규칙에서는 둘 수 없습니다. 대국을 멈췄으며 승패는 기록하지 않습니다.",
  },
  // A non-breaking hyphen (U+2011) keeps a wrapped message from splitting the kind's name.
  ThTh: {
    gomokuTheEngine: "เอนจิน",
    gomokuFiveBlack: "ฝ่ายดำเรียงครบห้า ฝ่ายดำชนะ",
    gomokuFiveWhite: "ฝ่ายขาวเรียงครบห้า ฝ่ายขาวชนะ",
    gomokuDraw: "กระดานเต็มแล้ว เกมนี้เสมอ",
    gomokuDrawShort: "เสมอ (กระดานเต็ม)",
    gomokuPassDraw: "ทั้งสองฝ่ายผ่านติดต่อกัน เกมนี้เสมอ",
    gomokuPassDrawShort: "เสมอ (ทั้งสองฝ่ายผ่านติดต่อกัน)",
    gomokuKindDoubleThree: "สาม\u2011สาม",
    gomokuKindDoubleFour: "สี่\u2011สี่",
    gomokuKindOverline: "เรียงเกินห้า",
    gomokuForbiddenStop: "ตาที่ {0}: {1} จะเดินที่ {2} ซึ่งเป็นตาต้องห้ามของฝ่ายดำ ({3}) กติกา{4}ไม่อนุญาต เกมหยุดแล้วโดยไม่บันทึกผล",
  },
});

/** The notice of a game won by five in a row (`winner`), or drawn (`winner` null) on a full board
 *  or by both sides passing in a row (`draw`). */
export function gomokuEndText(winner: Stone | null, draw: DrawReason | null): string {
  if (winner === null) return product(draw === "TwoPasses" ? "gomokuPassDraw" : "gomokuDraw");
  return product(winner === "Black" ? "gomokuFiveBlack" : "gomokuFiveWhite");
}

/** A drawn Gomoku game in an engine match's end line. */
export function gomokuDrawShortText(draw: DrawReason | null): string {
  return product(draw === "TwoPasses" ? "gomokuPassDrawShort" : "gomokuDrawShort");
}

/** The message of a game stopped because `engine` chose a 禁手点 for Black: the move, where, the
 *  kind and the record's rule. */
export function forbiddenStopText(f: ForbiddenMoveView, engine: string): string {
  const v = state.view!;
  const { width, height } = v.document.size;
  const coordinate = frameCoordinate(f.point, v.settings.display.coordinateStyle, width, height);
  const rule = product(`rule${v.document.gomoku_rule ?? "Renju"}`);
  return product("gomokuForbiddenStop", f.move_number, engine, coordinate, product(`gomokuKind${f.kind}`), rule);
}
